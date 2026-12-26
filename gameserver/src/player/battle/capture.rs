//! Opt-in diagnostics owned by the game server. Record typed battle data rather than network packets.
use std::{
    env,
    fs::{File, OpenOptions},
    io::Write,
    path::PathBuf,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};

use common::time::ServerTime;
use serde::Serialize;
use serde_json::{Value, json};
use sonettobuf::{
    ActEffect, BeginRoundRequest, BuffInfo, Fight, FightEntityInfo, FightRound, FightStep,
    FightTeam, UseClothSkillRequest, UseQteSkillRequest, effect_type_enum::EffectType,
    fight_step::ActType,
};
use sqlx::SqlitePool;

use super::ActiveBattle;

const LOG_ENV: &str = "ENIGMA_BATTLE_REPLAY_LOG";
const SCHEMA_VERSION: u32 = 1;
static LOG: OnceLock<Mutex<Option<File>>> = OnceLock::new();
static NEXT_ATTEMPT: AtomicU64 = AtomicU64::new(1);

pub(crate) fn init() {
    let Some(path) = env::var_os(LOG_ENV)
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
    else {
        return;
    };
    let open = || -> std::io::Result<File> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        writeln!(
            file,
            "{}",
            json!({
                "schemaVersion": SCHEMA_VERSION,
                "event": "session",
                "timestampMs": ServerTime::now_ms(),
            })
        )?;
        Ok(file)
    };
    match open() {
        Ok(file) => {
            let _ = LOG.set(Mutex::new(Some(file)));
            tracing::info!(?path, "Battle replay log enabled");
        }
        Err(error) => tracing::warn!(?path, %error, "Unable to open battle replay log"),
    }
}

fn enabled() -> bool {
    LOG.get()
        .is_some_and(|log| log.lock().is_ok_and(|file| file.is_some()))
}

pub(crate) struct Record(Vec<u8>);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Envelope<'a> {
    schema_version: u32,
    event: &'a str,
    timestamp_ms: i64,
    fight_id: i64,
    chapter_id: i32,
    episode_id: i32,
    battle_id: i32,
    #[serde(flatten)]
    details: Value,
}

fn encode(active: &ActiveBattle, event: &str, details: Value) -> Option<Record> {
    let envelope = Envelope {
        schema_version: SCHEMA_VERSION,
        event,
        timestamp_ms: ServerTime::now_ms(),
        fight_id: active.fight_id?,
        chapter_id: active.chapter_id,
        episode_id: active.episode_id,
        battle_id: active.battle_id,
        details,
    };
    match serde_json::to_vec(&envelope) {
        Ok(mut line) => {
            line.push(b'\n');
            Some(Record(line))
        }
        Err(error) => {
            tracing::warn!(%error, event, "Unable to serialize battle replay event");
            None
        }
    }
}

pub(crate) fn write(record: Option<Record>) {
    let (Some(record), Some(log)) = (record, LOG.get()) else {
        return;
    };
    let Ok(mut guard) = log.lock() else {
        return;
    };
    if let Some(file) = guard.as_mut()
        && let Err(error) = file.write_all(&record.0)
    {
        *guard = None;
        tracing::warn!(%error, "Unable to write battle replay log");
    }
}

pub(super) async fn start(active: &ActiveBattle, db: &SqlitePool, player_id: i64, resumed: bool) {
    if !enabled() {
        return;
    }
    let mane_formation = match crate::logic::activity::mane_formation(
        db,
        player_id,
        active.episode_id,
        active.battle_id,
    )
    .await
    {
        Ok(formation) => formation,
        Err(error) => {
            tracing::warn!(fight_id = active.fight_id, %error, "Unable to include Mane formation");
            None
        }
    };
    let (fight, round) = if resumed {
        let (fight, _) = active.runtime.reconnect_state();
        (Some(fight), None)
    } else {
        let reply = active.start_reply();
        (reply.fight, reply.round)
    };
    write(encode(
        active,
        if resumed { "fightResume" } else { "fightStart" },
        json!({
            "seed": active.seed.to_string(),
            "fightVersion": active.runtime.fight_version(),
            "currentRound": active.current_round(),
            "isReplay": active.is_replay,
            "isBalance": active.start_request.as_ref().and_then(|request| request.is_balance),
            "multiplication": active.multiplication,
            "towerType": active.tower_type,
            "towerId": active.tower_id,
            "layerId": active.layer_id,
            "difficulty": active.difficulty,
            "act229": active.act229_context,
            "selection": active.fight_group.as_ref().map(|group| json!({
                "heroList": group.hero_list,
                "subHeroList": group.sub_hero_list,
                "clothId": group.cloth_id,
                "equips": group.equips,
                "trialHeroList": group.trial_hero_list,
                "activity104Equips": group.activity104_equips,
                "exInfos": group.ex_infos,
                "assistHeroUid": group.assist_hero_uid,
                "assistBossId": group.assist_boss_id,
            })),
            "maneFormation": mane_formation,
            "teams": fight.as_ref().map(teams),
            "hand": hand(active),
            "opening": round.as_ref().map(timeline),
            "committedInputs": resumed.then_some(&active.rounds),
            "pendingClothSkills": resumed.then_some(&active.pending_cloth_skill_opers),
        }),
    ));
}

pub(crate) fn round_input(active: &ActiveBattle, request: &BeginRoundRequest) -> Option<u64> {
    if !enabled() {
        return None;
    }
    let attempt_id = NEXT_ATTEMPT.fetch_add(1, Ordering::Relaxed);
    let record = encode(
        active,
        "roundInput",
        json!({
            "attemptId": attempt_id,
            "round": active.current_round(),
            "request": request,
            "handBefore": hand(active),
        }),
    )?;
    write(Some(record));
    Some(attempt_id)
}

pub(crate) fn round_result(
    active: &ActiveBattle,
    attempt_id: Option<u64>,
    round_number: i32,
    round: Option<&FightRound>,
) -> Option<Record> {
    let (attempt_id, round) = (attempt_id?, round?);
    if !enabled() {
        return None;
    }
    let (fight, _) = active.runtime.reconnect_state();
    encode(
        active,
        "roundResult",
        json!({
            "attemptId": attempt_id,
            "round": round_number,
            "nextRound": round.cur_round,
            "isFinished": round.is_finish,
            "outcome": outcome(active),
            "handAfter": hand(active),
            "timeline": timeline(round),
            "teamsAfter": teams(&fight),
            "activityScore": active.runtime.activity_score(),
            "statistics": active.runtime.attack_statistics(),
        }),
    )
}

pub(crate) fn cloth_skill(
    active: &ActiveBattle,
    request: &UseClothSkillRequest,
    round: Option<&FightRound>,
) -> Option<Record> {
    if !enabled() {
        return None;
    }
    encode(
        active,
        "clothSkill",
        json!({
            "round": active.current_round(),
            "request": request,
            "timeline": round.map(timeline),
            "handAfter": hand(active),
        }),
    )
}

pub(crate) fn qte_round(
    active: &ActiveBattle,
    request: Option<&UseQteSkillRequest>,
    round: Option<&FightRound>,
) -> Option<Record> {
    if !enabled() {
        return None;
    }
    let (fight, _) = active.runtime.reconnect_state();
    encode(
        active,
        if request.is_some() {
            "qteSkill"
        } else {
            "qteEnter"
        },
        json!({
            "round": active.current_round(),
            "request": request,
            "qteTotalHurt": round.and_then(|round| round.qte_total_hurt),
            "timeline": round.map(timeline),
            "teamsAfter": teams(&fight),
            "activityScore": active.runtime.activity_score(),
            "statistics": active.runtime.attack_statistics(),
        }),
    )
}

pub(crate) fn finish(active: &ActiveBattle, aborted: bool) {
    if enabled() {
        write(encode(
            active,
            "fightEnd",
            json!({
                "round": active.current_round(),
                "aborted": aborted,
                "outcome": outcome(active),
                "activityScore": active.runtime.activity_score(),
                "statistics": active.runtime.attack_statistics(),
            }),
        ));
    }
}

fn outcome(active: &ActiveBattle) -> &'static str {
    use ::battle::BattleOutcome::*;
    match active.runtime.outcome() {
        Victory => "victory",
        Defeat => "defeat",
        OutOfRounds => "outOfRounds",
        Unfinished => "unfinished",
    }
}

fn hand(active: &ActiveBattle) -> Value {
    hand_state(active.card_info_push())
}

pub(super) fn hand_state(cards: sonettobuf::CardInfoPush) -> Value {
    json!({
        "cards": cards.card_group,
        "actionPoints": cards.act_point,
        "remainingMoves": cards.move_num,
        "extraMoveActions": cards.extra_move_act,
    })
}

pub(super) fn teams(fight: &Fight) -> Value {
    json!({
        "attacker": fight.attacker.as_ref().map(team),
        "defender": fight.defender.as_ref().map(team),
        "wave": fight.cur_wave,
        "magicCircle": fight.magic_circle,
    })
}

fn team(team: &FightTeam) -> Value {
    json!({
        "front": team.entitys.iter().map(entity).collect::<Vec<_>>(),
        "reserve": team.sub_entitys.iter().map(entity).collect::<Vec<_>>(),
        "assistBoss": team.assist_boss.as_ref().map(entity),
        "emitter": team.emitter.as_ref().map(entity),
        "clothId": team.cloth_id,
        "bloodPool": team.blood_pool,
        "indicators": team.indicators,
        "qteInfo": team.qte_info,
    })
}

fn entity(entity: &FightEntityInfo) -> Value {
    json!({
        "uid": entity.uid,
        "modelId": entity.model_id,
        "position": entity.position,
        "level": entity.level,
        "portraitLevel": entity.ex_skill_level,
        "skinId": entity.skin,
        "career": entity.career,
        "trialId": entity.trial_id,
        "destinyRank": entity.destiny_rank,
        "destinyStone": entity.destiny_stone,
        "equipUid": entity.equip_uid,
        "equips": entity.equips,
        "trialEquip": entity.trial_equip,
        "maxHp": entity.attr.as_ref().and_then(|attr| attr.hp),
        "hp": entity.current_hp,
        "shield": entity.shield_value,
        "moxie": entity.ex_point,
        "attributes": entity.attr,
        "skillGroup1": entity.skill_group1,
        "skillGroup2": entity.skill_group2,
        "ultimateSkillId": entity.ex_skill,
        "passiveSkillIds": entity.passive_skill,
        "buffs": entity.buffs.iter().map(buff).collect::<Vec<_>>(),
        "powers": entity.power_infos,
    })
}

fn buff(buff: &BuffInfo) -> Value {
    json!({
        "buffId": buff.buff_id,
        "uid": buff.uid,
        "sourceUid": buff.from_uid,
        "duration": buff.duration,
        "layer": buff.layer,
        "count": buff.count,
    })
}

fn timeline(round: &FightRound) -> Value {
    json!({
        "steps": round.fight_step.iter().map(step).collect::<Vec<_>>(),
        "nextRoundOpening": round.next_round_begin_step.iter().map(step).collect::<Vec<_>>(),
        "aiCards": round.ai_use_cards,
        "specialAttributes": round.hero_sp_attributes,
    })
}

fn step(step: &FightStep) -> Value {
    let action = step.act_type.and_then(|kind| ActType::try_from(kind).ok());
    json!({
        "action": action.map(|kind| kind.as_str_name()),
        "actionType": step.act_type,
        "actionId": step.act_id,
        "skillId": step.act_id.filter(|_| action == Some(ActType::Skill)),
        "cardIndex": step.card_index,
        "sourceUid": step.from_id,
        "targetUid": step.to_id,
        "fakeTimeline": step.fake_timeline,
        "effects": step.act_effect.iter().filter_map(effect).collect::<Vec<_>>(),
    })
}

fn effect(effect: &ActEffect) -> Option<Value> {
    let kind = effect
        .effect_type
        .and_then(|kind| EffectType::try_from(kind).ok());
    let hit_preview = matches!(
        kind,
        Some(EffectType::Nuodikarandomattack | EffectType::Nuodikateamattack)
    );
    if kind == Some(EffectType::None)
        && effect.hurt_info.is_none()
        && effect.fight_step.is_none()
        && effect.buff_act_info.is_none()
        && effect.buff.is_none()
    {
        return None;
    }
    let hurt = effect.hurt_info.as_ref();
    let critical = if hit_preview {
        effect
            .effect_num1
            .map(|value| value == EffectType::Crit as i32)
    } else {
        hurt.map(|hurt| hurt.critical.unwrap_or(kind == Some(EffectType::Crit)))
    };
    let marker = hit_preview
        .then(|| {
            let (index, points) = effect.reserve_str.as_deref()?.split_once('#')?;
            Some((index.parse::<i32>().ok()?, points.parse::<i32>().ok()?))
        })
        .flatten();
    Some(json!({
        "effect": kind.map(|kind| kind.as_str_name()),
        "effectType": effect.effect_type,
        "targetUid": effect.target_id,
        "value": effect.effect_num,
        "value1": effect.effect_num1,
        "configEffect": effect.config_effect,
        "buffActId": effect.buff_act_id,
        "buff": effect.buff.as_ref().map(buff),
        "buffAct": effect.buff_act_info,
        "damage": hurt.and_then(|hurt| hurt.damage),
        "hpLost": hurt.and_then(|hurt| hurt.reduce_hp).map(|delta| delta.saturating_neg().max(0)),
        "shieldLost": hurt.and_then(|hurt| hurt.reduce_shield).map(i32::saturating_abs)
            .or_else(|| hurt.and_then(|hurt| absorption_map_loss(hurt, "reduceShieldBuffMap"))),
        "teamShieldLost": hurt.and_then(|hurt| absorption_map_loss(hurt, "reduceTeamShareShieldBuffMap")),
        "absorbHurtParam": hurt.and_then(|hurt| hurt.absorb_hurt_param.as_deref()),
        "damageSourceUid": hurt.and_then(|hurt| hurt.from_uid),
        "damageSkillId": hurt.and_then(|hurt| hurt.skill_id).filter(|&id| id != 0),
        "damageFromType": hurt.and_then(|hurt| hurt.damage_from_type),
        "critical": critical,
        "careerRestraint": hurt.and_then(|hurt| hurt.career_restraint),
        "hitPreview": hit_preview,
        "hitIndex": marker.map(|(index, _)| index),
        "sacrificePoints": marker.map(|(_, points)| points),
        "nestedStep": effect.fight_step.as_ref().map(step),
    }))
}

fn absorption_map_loss(hurt: &sonettobuf::FightHurtInfo, key: &str) -> Option<i32> {
    let map: Value = serde_json::from_str(hurt.absorb_hurt_param.as_deref()?).ok()?;
    let entries = map.get(key)?.as_str()?;
    if entries.is_empty() {
        return Some(0);
    }
    entries.split([';', '|', ',']).try_fold(0i32, |total, entry| {
        let (_, amount) = entry.split_once('#')?;
        total.checked_add(amount.parse::<i32>().ok()?.saturating_abs())
    })
}

#[cfg(test)]
mod tests {
    use sonettobuf::{EquipRecord, FightHurtInfo};

    use super::*;

    #[test]
    fn captured_damage_retains_v7_shield_absorption_and_clipped_hp_separately() {
        let raw = r#"{"consumeFakeHpBuffMap":"","reduceTeamShareShieldBuffMap":"","reduceShieldBuffMap":"1137#9888"}"#;
        let captured = effect(&ActEffect {
            target_id: Some(10),
            effect_type: Some(EffectType::Damage as i32),
            effect_num: Some(13_491),
            hurt_info: Some(FightHurtInfo {
                damage: Some(13_491), reduce_hp: Some(-13_410),
                reduce_shield: None, absorb_hurt_param: Some(raw.into()),
                ..Default::default()
            }), ..Default::default()
        }).unwrap();
        assert_eq!(captured["damage"], 13_491);
        assert_eq!(captured["hpLost"], 13_410);
        assert_eq!(captured["shieldLost"], 9_888);
        assert_eq!(captured["teamShieldLost"], 0);
        assert_eq!(captured["absorbHurtParam"], raw);
        assert!(absorption_map_loss(&FightHurtInfo {
            absorb_hurt_param: Some("invalid".into()), ..Default::default()
        }, "reduceShieldBuffMap").is_none());
    }

    #[test]
    fn round_trace_separates_hit_previews_from_actual_hp_loss() {
        let inner = FightStep {
            act_type: Some(ActType::Skill as i32),
            act_id: Some(31201173),
            from_id: Some(10),
            to_id: Some(-1),
            act_effect: vec![
                ActEffect {
                    target_id: Some(-1),
                    effect_type: Some(EffectType::Nuodikarandomattack as i32),
                    effect_num: Some(900),
                    effect_num1: Some(EffectType::Crit as i32),
                    reserve_str: Some("1#8".into()),
                    ..Default::default()
                },
                ActEffect {
                    target_id: Some(-1),
                    effect_type: Some(EffectType::Crit as i32),
                    effect_num: Some(760),
                    hurt_info: Some(FightHurtInfo {
                        damage: Some(760),
                        reduce_hp: Some(-714),
                        from_uid: Some(10),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let round = FightRound {
            fight_step: vec![FightStep {
                act_effect: vec![ActEffect {
                    fight_step: Some(inner),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        let timeline = timeline(&round);
        let nested = &timeline["steps"][0]["effects"][0]["nestedStep"];
        assert_eq!(nested["skillId"], 31201173);
        assert_eq!(nested["sourceUid"], 10);
        let preview = &nested["effects"][0];
        assert_eq!(preview["targetUid"], -1);
        assert_eq!(preview["hitPreview"], true);
        assert_eq!(preview["critical"], true);
        assert_eq!(preview["value"], 900);
        assert_eq!(preview["hitIndex"], 1);
        assert!(preview["hpLost"].is_null());
        let damage = &nested["effects"][1];
        assert_eq!(damage["hitPreview"], false);
        assert_eq!(damage["critical"], true);
        assert_eq!(damage["damage"], 760);
        assert_eq!(damage["hpLost"], 714);
    }

    #[test]
    fn roster_keeps_loadout_and_omits_account_identity() {
        let row = entity(&FightEntityInfo {
            uid: Some(10),
            user_id: Some(2000),
            model_id: Some(3120),
            equips: vec![EquipRecord {
                equip_id: Some(1548),
                equip_lv: Some(60),
                refine_lv: Some(5),
                ..Default::default()
            }],
            ..Default::default()
        });
        assert_eq!(row["uid"], 10);
        assert_eq!(row["modelId"], 3120);
        assert_eq!(row["equips"][0]["equipId"], 1548);
        assert_eq!(row["equips"][0]["refineLv"], 5);
        assert!(row.get("userId").is_none());
    }
}

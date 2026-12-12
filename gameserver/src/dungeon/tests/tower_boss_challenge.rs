use super::{permanent_tower::isolated_pool, runtime};
use crate::{
    dungeon::FightResult,
    handlers::dungeon::{on_dungeon_end_dungeon, on_fight_end_fight},
    net::{
        app::AppState, context::ConnectionContext, outbound::CommandPacket, packet::ClientPacket,
    },
    player::{Player, PlayerState, battle::ActiveBattle},
    tower,
};
use config::{configs, tower_boss_episode::TowerBossEpisode};
use database::{
    db::game::battle::{NewFightInstance, create_fight_instance, load_active_fight},
    models::game::tower::TowerType,
};
use logic::reward;
use prost::Message;
use sonettobuf::{
    CmdId, EndDungeonPush, EndDungeonRequest, EndFightPush, EndFightRequest, Fight,
    FightEntityInfo, FightEquip, FightGroup, FightTeam, TowerBattleFinishPush,
};
use sqlx::SqlitePool;
use std::collections::BTreeMap;
use tokio::sync::mpsc;

const BOSS_TOWER: i32 = TowerType::Boss.id();
const PLAYER: i64 = 976501;
const ASHEN_BEAST: i32 = 4;
const END_COMMANDS: [CmdId; 2] = [CmdId::FightEndFightCmd, CmdId::DungeonEndDungeonCmd];

async fn make_active(db: &SqlitePool, floor: &TowerBossEpisode, won: bool) -> ActiveBattle {
    let tables = configs::get();
    let episode = tables.episode.get(floor.episode_id).unwrap();
    let battle = tables.battle.get(episode.battle_id).unwrap();
    let target = battle
        .win_condition
        .strip_prefix("3#")
        .map(|id| id.parse::<i32>().unwrap());
    let mut defenders = vec![FightEntityInfo {
        uid: Some(-1),
        model_id: target,
        current_hp: Some(if won { 0 } else { 100 }),
        ..Default::default()
    }];
    if target.is_some() {
        // A configured defeat target can end the fight while its allies live.
        defenders.push(FightEntityInfo {
            uid: Some(-2),
            current_hp: Some(100),
            ..Default::default()
        });
    }
    let fight_id = create_fight_instance(
        db,
        NewFightInstance {
            user_id: PLAYER,
            episode_id: floor.episode_id,
            battle_id: episode.battle_id,
            multiplication: 1,
            entry_cost: "{}",
            checkpoint: "{}",
            created_at: 0,
        },
    )
    .await
    .unwrap();
    let active = ActiveBattle {
        tower_type: Some(BOSS_TOWER),
        tower_id: Some(floor.tower_id),
        layer_id: Some(floor.layer_id),
        difficulty: Some(0),
        chapter_id: episode.chapter_id,
        episode_id: floor.episode_id,
        battle_id: episode.battle_id,
        fight_id: Some(fight_id),
        fight_group: Some(FightGroup {
            hero_list: vec![1],
            equips: vec![FightEquip {
                hero_uid: Some(1),
                equip_uid: vec![7001],
                ..Default::default()
            }],
            ..Default::default()
        }),
        runtime: runtime(Fight {
            episode_id: Some(floor.episode_id),
            battle_id: Some(episode.battle_id),
            cur_round: Some(1),
            attacker: Some(FightTeam {
                entitys: vec![FightEntityInfo {
                    uid: Some(1),
                    model_id: Some(3120),
                    current_hp: Some(if won { 100 } else { 0 }),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            defender: Some(FightTeam {
                entitys: defenders,
                ..Default::default()
            }),
            ..Default::default()
        }),
        ..Default::default()
    };
    assert_eq!(active.is_victory(), won);
    active
}

async fn end_fight(ctx: &mut ConnectionContext, command: CmdId, abort: bool) {
    let mut packet = ClientPacket {
        sequence: 0,
        cmd_id: command as i16,
        up_tag: 1,
        data: Vec::new(),
    };
    if command == CmdId::FightEndFightCmd {
        packet.data = EndFightRequest {
            is_abort: Some(abort),
        }
        .encode_to_vec();
        on_fight_end_fight(ctx, packet).await.unwrap();
    } else {
        packet.data = EndDungeonRequest {
            is_abort: Some(abort),
            ..Default::default()
        }
        .encode_to_vec();
        on_dungeon_end_dungeon(ctx, packet).await.unwrap();
    }
    assert!(ctx.player().unwrap().battle.active_snapshot().is_none());
    assert!(
        load_active_fight(ctx.state.db, PLAYER)
            .await
            .unwrap()
            .is_none()
    );
}

fn result_packets(
    packets: &mut mpsc::Receiver<CommandPacket>,
    command: CmdId,
    result: FightResult,
) -> (TowerBattleFinishPush, EndDungeonPush) {
    let mut finish = None;
    let mut dungeon = None;
    let mut ended = false;
    let mut replied = false;
    while let Ok(packet) = packets.try_recv() {
        match packet {
            CommandPacket::Push { cmd_id, body, .. }
                if cmd_id == CmdId::TowerBattleFinishPushCmd =>
            {
                assert!(finish.is_none() && !ended);
                finish = Some(TowerBattleFinishPush::decode(&*body).unwrap());
            }
            CommandPacket::Push { cmd_id, body, .. }
                if cmd_id == CmdId::DungeonEndDungeonPushCmd =>
            {
                assert!(dungeon.is_none() && !ended);
                dungeon = Some(EndDungeonPush::decode(&*body).unwrap());
            }
            CommandPacket::Push { cmd_id, body, .. } if cmd_id == CmdId::FightEndFightPushCmd => {
                assert!(finish.is_some() && dungeon.is_some() && !ended);
                let end = EndFightPush::decode(&*body).unwrap();
                assert_eq!(end.record.unwrap().fight_result, Some(result as i32));
                ended = true;
            }
            CommandPacket::Reply {
                cmd_id,
                result_code,
                ..
            } => {
                assert_eq!((cmd_id, result_code), (command, 0));
                assert!(ended && !replied);
                replied = true;
            }
            _ => {}
        }
    }
    assert!(replied);
    (finish.unwrap(), dungeon.unwrap())
}

#[tokio::test]
async fn every_blueprint_boss_layer_settles_via_both_end_commands() {
    for command in END_COMMANDS {
        let pool = isolated_pool(PLAYER).await;
        let tables = configs::get();
        let state = Box::leak(Box::new(AppState::new(pool, tables)));
        let (outbound, mut packets) = mpsc::channel(32);
        let mut ctx = ConnectionContext::new(outbound, state);
        ctx.player = Some(Player::new(PLAYER, PlayerState::new(PLAYER, 0)));

        let mut floors: Vec<_> = tables.tower_boss_episode.iter().collect();
        floors.sort_unstable_by_key(|row| (row.tower_id, row.layer_id));
        let mut item_totals = BTreeMap::<u32, i32>::new();
        let mut passed = BTreeMap::<i32, (i32, i32)>::new();
        for floor in floors {
            let active = make_active(state.db, floor, true).await;
            let chapter_id = active.chapter_id;
            ctx.player_mut().unwrap().battle.restore_active(active);
            end_fight(&mut ctx, command, false).await;
            let (finish, dungeon) = result_packets(&mut packets, command, FightResult::Succ);
            assert_eq!(
                (
                    finish.r#type,
                    finish.tower_id,
                    finish.layer_id,
                    finish.boss_level
                ),
                (
                    Some(BOSS_TOWER),
                    Some(floor.tower_id),
                    Some(floor.layer_id),
                    Some(floor.boss_level)
                ),
            );
            let layer = finish.layer.unwrap();
            let finished_episode = &layer.episode_n_os[0];
            assert_eq!(finished_episode.status, Some(1));
            assert_eq!(finished_episode.episode_id, Some(floor.episode_id));
            assert_eq!(finished_episode.heros[0].hero_id, Some(3120));
            assert_eq!(finished_episode.heros[0].equip_uid, vec![7001]);
            assert_eq!(
                (
                    dungeon.chapter_id,
                    dungeon.episode_id,
                    dungeon.first_pass,
                    dungeon.total_round
                ),
                (
                    Some(chapter_id),
                    Some(floor.episode_id),
                    Some(true),
                    Some(1)
                ),
            );
            let configured = reward::parse_strict(&floor.first_reward)
                .unwrap()
                .material_changes();
            let sent: Vec<_> = dungeon
                .first_bonus
                .iter()
                .map(|item| {
                    (
                        item.materil_type.unwrap(),
                        item.materil_id.unwrap(),
                        item.quantity.unwrap(),
                    )
                })
                .collect();
            assert_eq!(sent, configured);
            for (kind, id, quantity) in configured {
                assert_eq!(kind, 1);
                *item_totals.entry(id).or_default() += quantity;
            }
            passed.insert(floor.tower_id, (floor.layer_id, floor.boss_level));
        }

        // Reopening the tower reads the same progress and level from the save.
        let info = tower::info(state.db, PLAYER).await.unwrap();
        assert_eq!(info.towers.len(), tables.tower_boss.iter().count());
        for entry in info.towers {
            let tower_id = entry.tower_id.unwrap();
            let (layer, level) = passed[&tower_id];
            assert_eq!(entry.pass_layer_id, Some(layer));
            let boss_id = tables
                .tower_boss
                .iter()
                .find(|row| row.tower_id == tower_id)
                .unwrap()
                .boss_id;
            let blueprint = info
                .assist_bosses
                .iter()
                .find(|row| row.id == Some(boss_id))
                .unwrap();
            assert_eq!(blueprint.level, Some(level));
            let points: i32 = tables
                .tower_assist_development(boss_id)
                .map(|row| row.talent_point)
                .sum();
            assert!(!blueprint.talent_plans.is_empty());
            for plan in &blueprint.talent_plans {
                assert_eq!(plan.talent_point, Some(points));
            }
        }
        let inventory: Vec<(u32, i32)> = sqlx::query_as(
            "SELECT item_id, quantity FROM items WHERE user_id = ? ORDER BY item_id",
        )
        .bind(PLAYER)
        .fetch_all(state.db)
        .await
        .unwrap();
        assert_eq!(inventory, item_totals.into_iter().collect::<Vec<_>>());
    }
}

#[tokio::test]
async fn ashen_beast_failure_abort_and_replay_cannot_grant_first_rewards() {
    let pool = isolated_pool(PLAYER).await;
    let tables = configs::get();
    let state = Box::leak(Box::new(AppState::new(pool, tables)));
    let (outbound, mut packets) = mpsc::channel(32);
    let mut ctx = ConnectionContext::new(outbound, state);
    ctx.player = Some(Player::new(PLAYER, PlayerState::new(PLAYER, 0)));
    let first = tables
        .tower_boss_episode
        .iter()
        .find(|row| row.episode_id == 90100401)
        .unwrap();
    let second = tables
        .tower_boss_episode
        .iter()
        .find(|row| row.episode_id == 90100402)
        .unwrap();

    for command in END_COMMANDS {
        for (won, abort, result) in [
            (false, false, FightResult::Fail),
            (true, true, FightResult::Abort),
        ] {
            let active = make_active(state.db, first, won).await;
            ctx.player_mut().unwrap().battle.restore_active(active);
            end_fight(&mut ctx, command, abort).await;
            let (finish, dungeon) = result_packets(&mut packets, command, result);
            assert_eq!(finish.tower_id, Some(ASHEN_BEAST));
            assert_eq!(dungeon.star, Some(0));
            assert_eq!(dungeon.first_pass, Some(false));
            assert!(dungeon.first_bonus.is_empty());
        }
    }
    assert!(
        tower::info(state.db, PLAYER)
            .await
            .unwrap()
            .towers
            .is_empty()
    );

    for floor in [first, second] {
        let active = make_active(state.db, floor, true).await;
        ctx.player_mut().unwrap().battle.restore_active(active);
        end_fight(&mut ctx, CmdId::FightEndFightCmd, false).await;
        let (_, dungeon) = result_packets(&mut packets, CmdId::FightEndFightCmd, FightResult::Succ);
        assert_eq!(dungeon.first_pass, Some(true));
    }
    end_fight(&mut ctx, CmdId::DungeonEndDungeonCmd, false).await;
    assert!(matches!(
        packets.try_recv().unwrap(),
        CommandPacket::Reply { result_code: 0, .. }
    ));
    assert!(packets.try_recv().is_err());

    tower::reset_sub_episode(
        state.db,
        PLAYER,
        BOSS_TOWER,
        ASHEN_BEAST,
        1,
        first.episode_id,
    )
    .await
    .unwrap();
    let active = make_active(state.db, first, true).await;
    ctx.player_mut().unwrap().battle.restore_active(active);
    end_fight(&mut ctx, CmdId::DungeonEndDungeonCmd, false).await;
    let (finish, dungeon) =
        result_packets(&mut packets, CmdId::DungeonEndDungeonCmd, FightResult::Succ);
    assert_eq!(finish.boss_level, Some(2));
    assert_eq!(dungeon.first_pass, Some(false));
    assert!(dungeon.first_bonus.is_empty());
    let info = tower::info(state.db, PLAYER).await.unwrap();
    assert_eq!(info.towers[0].pass_layer_id, Some(2));
    let quantity: i32 =
        sqlx::query_scalar("SELECT quantity FROM items WHERE user_id = ? AND item_id = 620101")
            .bind(PLAYER)
            .fetch_one(state.db)
            .await
            .unwrap();
    assert_eq!(quantity, 160);
}

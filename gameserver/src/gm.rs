use anyhow::Result;
use database::{
    db::game::{block_packages, currencies, dungeons, equipment, items},
    models::game::{currencies::UserCurrencyModel, heros::UserHeroModel, items::UserItemModel},
};
use muipserver::{GmRequest, GmResponse, MaterialQuery};
use serde::Serialize;
use sonettobuf::{
    BlockPackageGainPush, ChapterMapElementUpdatePush, ChapterMapUpdatePush, CmdId,
    CurrencyChangePush, DungeonUpdatePush, EquipUpdatePush, HeroSkinGainPush, HeroUpdatePush,
    ItemChangePush, MapElementReply, MaterialChangePush, MaterialData, PlayerCardInfoPush,
    PlayerCloth, PlayerClothInfo, RewardPointUpdatePush, StoryFinishPush, UpdateBgmPush,
    UpdateGuidePush, UpdateOpenPush, prost::Message,
};
use std::collections::{BTreeMap, HashSet};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
};
use tracing::{info, warn};

#[cfg(test)]
mod college_tests;

use crate::{
    logic::reward,
    net::{app::AppState, outbound::CommandPacket},
};

pub async fn run_gm_listener(addr: String, state: &'static AppState) -> std::io::Result<()> {
    let listener = TcpListener::bind(&addr).await?;
    info!("MUIP GM bridge listening on {}", listener.local_addr()?);

    loop {
        let (stream, peer) = listener.accept().await?;
        tokio::spawn(async move {
            if let Err(err) = handle_connection(stream, state).await {
                warn!("MUIP GM connection {peer} failed: {err}");
            }
        });
    }
}

async fn handle_connection(stream: TcpStream, state: &'static AppState) -> std::io::Result<()> {
    let (reader, mut writer) = stream.into_split();
    let mut reader = BufReader::new(reader);
    let mut line = String::new();
    reader.read_line(&mut line).await?;

    let trimmed = line.trim();
    if trimmed.is_empty() {
        return write_response(&mut writer, GmResponse::err(400, "empty GM request")).await;
    }
    if is_http_request(trimmed) {
        return write_http_redirect(&mut writer).await;
    }

    let request = match serde_json::from_str::<GmRequest>(trimmed) {
        Ok(request) => request,
        Err(err) => {
            return write_response(
                &mut writer,
                GmResponse::err(400, format!("invalid GM request: {err}")),
            )
            .await;
        }
    };

    let response = match request {
        GmRequest::Status => status(state).await,
        GmRequest::ListPlayers => list_players(state),
        GmRequest::Dungeons => dungeon_catalog(),
        GmRequest::Heroes { player_uid } => hero_upgrade_catalog(state, player_uid).await,
        GmRequest::Materials { query } => materials(state, query).await,
        GmRequest::Execute {
            player_uid,
            command,
        } => execute(state, player_uid, command).await,
    };

    write_response(&mut writer, response).await
}

async fn write_response(
    writer: &mut (impl AsyncWriteExt + Unpin),
    response: GmResponse,
) -> std::io::Result<()> {
    let mut payload = serde_json::to_vec(&response).map_err(std::io::Error::other)?;
    payload.push(b'\n');
    writer.write_all(&payload).await?;
    writer.flush().await
}

fn is_http_request(line: &str) -> bool {
    line.starts_with("GET ") || line.starts_with("HEAD ")
}

async fn write_http_redirect(writer: &mut (impl AsyncWriteExt + Unpin)) -> std::io::Result<()> {
    let location = format!("http://127.0.0.1:{}/", common::muip_port());
    let body = format!(
        "<!doctype html><meta http-equiv=\"refresh\" content=\"0;url={0}\"><a href=\"{0}\">Open MUIP panel</a>",
        location
    );
    let response = format!(
        "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    writer.write_all(response.as_bytes()).await?;
    writer.flush().await
}

async fn status(state: &AppState) -> GmResponse {
    let online_players = state.online_player_ids();
    let player_count = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM users")
        .fetch_one(state.db)
        .await
        .unwrap_or_default() as usize;

    let mut response = GmResponse::ok("online");
    response.online = online_players.len();
    response.players = online_players
        .into_iter()
        .map(|id| id.to_string())
        .collect();
    response.data = Some(serde_json::json!({
        "online": response.online,
        "playerCount": player_count,
        "maxPlayers": 99999999,
        "players": response.players,
        "status": "online"
    }));
    response
}

fn list_players(state: &AppState) -> GmResponse {
    let players = state
        .online_player_ids()
        .into_iter()
        .map(|id| id.to_string())
        .collect::<Vec<_>>();

    let mut response = GmResponse::ok(format!("{} player(s) online", players.len()));
    response.online = players.len();
    response.players = players;
    response
}

fn dungeon_catalog() -> GmResponse {
    let tables = config::configs::get();
    let active_episodes = tables
        .story_episodes()
        .chain(tables.resource_episodes())
        .collect::<Vec<_>>();
    let active_chapter_ids = active_episodes
        .iter()
        .map(|episode| episode.chapter_id)
        .collect::<HashSet<_>>();
    let mut chapters = tables
        .chapter
        .iter()
        .filter(|chapter| {
            active_chapter_ids.contains(&chapter.id)
                && crate::logic::dungeon::chapter_missing_reward_heroes(chapter.id).is_empty()
        })
        .map(|chapter| DungeonCatalogChapter {
            id: chapter.id,
            name: resolve_name(
                tables,
                if chapter.name_en.is_empty() {
                    &chapter.name
                } else {
                    &chapter.name_en
                },
            ),
        })
        .collect::<Vec<_>>();
    let visible_chapter_ids = chapters
        .iter()
        .map(|chapter| chapter.id)
        .collect::<HashSet<_>>();
    let mut episodes = active_episodes
        .into_iter()
        .filter(|episode| visible_chapter_ids.contains(&episode.chapter_id))
        .map(|episode| DungeonCatalogEpisode {
            id: episode.id,
            chapter_id: episode.chapter_id,
            name: resolve_name(
                tables,
                if episode.name_en.is_empty() {
                    &episode.name
                } else {
                    &episode.name_en
                },
            ),
        })
        .collect::<Vec<_>>();
    chapters.sort_unstable_by_key(|chapter| chapter.id);
    episodes.sort_unstable_by_key(|episode| (episode.chapter_id, episode.id));

    GmResponse::ok_data("dungeons", DungeonCatalog { chapters, episodes })
}

async fn materials(state: &AppState, query: MaterialQuery) -> GmResponse {
    match material_catalog(state, query).await {
        Ok(catalog) => GmResponse::ok_data("materials", catalog),
        Err(err) => GmResponse::err(400, err.to_string()),
    }
}

async fn hero_upgrade_catalog(state: &AppState, player_id: i64) -> GmResponse {
    match build_hero_upgrade_catalog(state, player_id).await {
        Ok(catalog) => GmResponse::ok_data("heroes", catalog),
        Err(err) => GmResponse::err(400, err.to_string()),
    }
}

async fn execute(state: &'static AppState, player_uid: String, command: String) -> GmResponse {
    let Ok(player_id) = player_uid.parse::<i64>() else {
        return GmResponse::err(400, format!("invalid player_uid `{player_uid}`"));
    };

    let exists = match sqlx::query_scalar::<_, i64>("SELECT 1 FROM users WHERE id = ?")
        .bind(player_id)
        .fetch_optional(state.db)
        .await
    {
        Ok(exists) => exists,
        Err(err) => return GmResponse::err(500, format!("database error: {err}")),
    };
    if exists.is_none() {
        return GmResponse::err(404, format!("player `{player_uid}` was not found"));
    }

    match run_command(state, player_id, &command).await {
        Ok(response) => response,
        Err(err) => GmResponse::err(400, err.to_string()),
    }
}

async fn run_command(
    state: &'static AppState,
    player_id: i64,
    command: &str,
) -> Result<GmResponse> {
    let parts = command.split_whitespace().collect::<Vec<_>>();
    let Some(first) = parts.first() else {
        anyhow::bail!("command is required");
    };

    let args = match first.to_ascii_lowercase().as_str() {
        "bgm" => return unlock_bgms(state, player_id, &parts[1..]).await,
        "dungeon" => return unlock_dungeon(state, player_id, &parts[1..]).await,
        "guide" | "guides" => return complete_guides(state, player_id, &parts[1..]).await,
        "hero"
            if parts
                .get(1)
                .is_some_and(|arg| arg.eq_ignore_ascii_case("upgrade")) =>
        {
            return grant_hero_upgrade_materials(state, player_id, &parts[1..]).await;
        }
        "material" | "reward" | "give" | "add" => &parts[1..],
        kind if MaterialKind::parse(kind).is_some() => &parts[..],
        "status" => return Ok(status(state).await),
        "players" | "list" | "listplayers" | "list_players" => return Ok(list_players(state)),
        "help" | "?" => {
            return Ok(GmResponse::ok(
                "commands: help, status, players, bgm unlock all, guide complete all, hero upgrade materials <hero id> <1-180> <resonance 1-15> [destiny rank] [destiny stone id], dungeon unlock <stage|chapter> <id>, material <type> <id> <amount>, give <item|currency|exp|hero|skin|cloth|clothExp|equip|power|building|package|specialBlock|antique|insight> <id> <amount>",
            ));
        }
        _ => anyhow::bail!("unknown command '{}'", first),
    };

    grant(state, player_id, args).await
}

async fn grant_hero_upgrade_materials(
    state: &'static AppState,
    player_id: i64,
    args: &[&str],
) -> Result<GmResponse> {
    let [upgrade, materials, values @ ..] = args else {
        anyhow::bail!(
            "usage: hero upgrade materials <hero id> <1-180> <resonance 1-15> [destiny rank] [destiny stone id]"
        );
    };
    if !upgrade.eq_ignore_ascii_case("upgrade") || !materials.eq_ignore_ascii_case("materials") {
        anyhow::bail!(
            "usage: hero upgrade materials <hero id> <1-180> <resonance 1-15> [destiny rank] [destiny stone id]"
        );
    }
    let (hero_id, target_level, target_talent, destiny_target) = match values {
        [hero_id, target_level, target_talent] => (hero_id, target_level, target_talent, None),
        [hero_id, target_level, target_talent, destiny_rank, stone_id] => (
            hero_id,
            target_level,
            target_talent,
            Some(crate::logic::hero::DestinyMaterialTarget {
                rank: destiny_rank.parse::<i32>()?,
                stone_id: stone_id.parse::<i32>()?,
            }),
        ),
        _ => anyhow::bail!(
            "usage: hero upgrade materials <hero id> <1-180> <resonance 1-15> [destiny rank] [destiny stone id]"
        ),
    };
    let hero_id = hero_id.parse::<i32>()?;
    let target_level = target_level
        .parse::<i32>()
        .ok()
        .filter(|level| (1..=config::configs::get().max_character_level()).contains(level))
        .ok_or_else(|| anyhow::anyhow!("target level must be between 1 and 180"))?;
    let target_talent = target_talent
        .parse::<i32>()
        .ok()
        .filter(|talent| (1..=15).contains(talent))
        .ok_or_else(|| anyhow::anyhow!("resonance must be between 1 and 15"))?;

    let rewards = crate::logic::hero::HeroManager::new(player_id)
        .upgrade_materials(
            state.db,
            hero_id,
            target_level,
            target_talent,
            destiny_target,
        )
        .await?;
    let material_changes = rewards.material_changes();
    if material_changes.is_empty() {
        return Ok(GmResponse::ok("no hero upgrade materials are required"));
    }
    let applied = reward::RewardManager::new(player_id)
        .apply(state.db, rewards)
        .await?;
    let mut data = GrantData {
        user_id: player_id,
        rewards: material_changes
            .into_iter()
            .map(|(kind, id, amount)| RewardData {
                r#type: kind as i32,
                id: id as i32,
                amount,
            })
            .collect(),
        ..Default::default()
    };
    data.merge_rewards(applied);
    data.deduplicate();
    send_material_push(state, player_id, data.rewards.iter().cloned()).await?;
    send_snapshot_pushes(state, &data).await?;

    let message = destiny_target.map_or_else(
        || {
            format!(
                "granted hero upgrade materials through level {target_level} and resonance {target_talent}"
            )
        },
        |destiny| {
            format!(
                "granted materials for destiny stone {} through rank {}",
                destiny.stone_id, destiny.rank
            )
        },
    );
    Ok(GmResponse::ok_data(message, data))
}

async fn unlock_bgms(
    state: &'static AppState,
    player_id: i64,
    args: &[&str],
) -> Result<GmResponse> {
    if !matches!(args, [unlock, all] if unlock.eq_ignore_ascii_case("unlock") && all.eq_ignore_ascii_case("all"))
    {
        anyhow::bail!("usage: bgm unlock all");
    }

    let bgm_infos = crate::logic::preferences::PreferenceManager::new(player_id)
        .unlock_all_bgms(state.db)
        .await?;
    if bgm_infos.is_empty() {
        return Ok(GmResponse::ok("all BGM tracks are already unlocked"));
    }

    send_push(
        state,
        player_id,
        CmdId::UpdateBgmPushCmd,
        UpdateBgmPush {
            bgm_infos: bgm_infos.clone(),
        },
    )
    .await?;

    Ok(GmResponse::ok_data(
        format!("unlocked {} BGM tracks", bgm_infos.len()),
        bgm_infos,
    ))
}

async fn complete_guides(
    state: &'static AppState,
    player_id: i64,
    args: &[&str],
) -> Result<GmResponse> {
    if !matches!(args, [complete, all] if complete.eq_ignore_ascii_case("complete") && all.eq_ignore_ascii_case("all"))
    {
        anyhow::bail!("usage: guide complete all");
    }

    let guide_infos = crate::logic::guide::GuideManager::new(player_id)
        .complete_all(state.db)
        .await?;
    send_push(
        state,
        player_id,
        CmdId::UpdateGuidePushCmd,
        UpdateGuidePush {
            guide_infos: guide_infos.clone(),
        },
    )
    .await?;

    Ok(GmResponse::ok_data(
        format!("completed {} guides", guide_infos.len()),
        guide_infos,
    ))
}

async fn unlock_dungeon(
    state: &'static AppState,
    player_id: i64,
    args: &[&str],
) -> Result<GmResponse> {
    if !args
        .first()
        .is_some_and(|arg| arg.eq_ignore_ascii_case("unlock"))
    {
        anyhow::bail!("usage: dungeon unlock <stage|chapter> <id>");
    }

    let kind = args.get(1).map(|arg| arg.to_ascii_lowercase());
    let id = args
        .get(2)
        .map(|id| parse_positive(id, "dungeon id"))
        .transpose()?;
    let target = id.map_or_else(
        || kind.clone().unwrap_or_default(),
        |id| format!("{} {id}", kind.as_deref().unwrap_or_default()),
    );
    let unlock = match (kind.as_deref(), id, args.len()) {
        (Some("stage" | "episode"), Some(id), 3) => {
            crate::logic::dungeon::DungeonManager::new(player_id)
                .unlock_stage(state.db, id)
                .await?
        }
        (Some("chapter"), Some(id), 3) => {
            crate::logic::dungeon::DungeonManager::new(player_id)
                .unlock_chapter(state.db, id)
                .await?
        }
        _ => anyhow::bail!("usage: dungeon unlock <stage|chapter> <id>"),
    };
    let crate::logic::dungeon::DungeonUnlock {
        changed,
        episodes,
        mut trails,
    } = unlock;
    if !changed {
        return Ok(GmResponse::ok(format!(
            "dungeon {target} is already unlocked"
        )));
    }

    let mut episodes = episodes;
    let mut material_totals = BTreeMap::<i32, BTreeMap<(u32, u32), i32>>::new();
    let mut reward_data = GrantData {
        user_id: player_id,
        ..Default::default()
    };
    for episode in &mut episodes {
        for (kind, id, amount) in std::mem::take(&mut episode.material_changes) {
            let total = material_totals
                .entry(episode.chapter_id)
                .or_default()
                .entry((kind, id))
                .or_default();
            *total = total.saturating_add(amount);
        }
        reward_data.merge_rewards(std::mem::take(&mut episode.rewards));
    }
    for (chapter_id, changes) in std::mem::take(&mut trails.material_changes) {
        for (kind, id, amount) in changes {
            let total = material_totals
                .entry(chapter_id)
                .or_default()
                .entry((kind, id))
                .or_default();
            *total = total.saturating_add(amount);
        }
    }
    reward_data.merge_rewards(std::mem::take(&mut trails.rewards));
    for rewards in material_totals.into_values() {
        let rewards = rewards
            .into_iter()
            .map(|((kind, id), amount)| RewardData {
                r#type: kind as i32,
                id: id as i32,
                amount,
            })
            .collect::<Vec<_>>();
        send_material_push(state, player_id, rewards.iter().cloned()).await?;
        reward_data.rewards.extend(rewards);
    }
    reward_data.deduplicate();
    send_snapshot_pushes(state, &reward_data).await?;
    for element_id in &trails.finished_element_ids {
        send_push(
            state,
            player_id,
            CmdId::MapElementCmd,
            MapElementReply {
                element_id: Some(*element_id),
                dialog_ids: Vec::new(),
                record: None,
            },
        )
        .await?;
    }
    for (chapter_id, value) in &trails.reward_points {
        send_push(
            state,
            player_id,
            CmdId::RewardPointUpdatePushCmd,
            RewardPointUpdatePush {
                chapter_id: Some(*chapter_id),
                value: Some(*value),
            },
        )
        .await?;
    }

    let chapter_type_nums = dungeons::get_chapter_type_nums(state.db, player_id)
        .await?
        .into_iter()
        .map(Into::into)
        .collect::<Vec<sonettobuf::UserChapterTypeNum>>();
    let completed_episode_ids = episodes
        .iter()
        .filter_map(|episode| episode.dungeon.as_ref().map(|dungeon| dungeon.episode_id))
        .collect::<Vec<_>>();
    let mut finished_story_ids = Vec::new();
    let mut unlocked_open_ids = Vec::new();
    for episode in episodes {
        for story_id in episode.finished_story_ids {
            send_push(
                state,
                player_id,
                CmdId::StoryFinishPushCmd,
                StoryFinishPush {
                    story_id: Some(story_id),
                },
            )
            .await?;
            finished_story_ids.push(story_id);
        }
        if !episode.open_infos.is_empty() {
            unlocked_open_ids.extend(
                episode
                    .open_infos
                    .iter()
                    .filter(|info| info.is_open)
                    .map(|info| info.id),
            );
            send_push(
                state,
                player_id,
                CmdId::UpdateOpenPushCmd,
                UpdateOpenPush {
                    open_infos: episode.open_infos,
                },
            )
            .await?;
        }
        if let Some(dungeon_info) = episode.dungeon {
            send_push(
                state,
                player_id,
                CmdId::DungeonUpdatePushCmd,
                DungeonUpdatePush {
                    dungeon_info: Some(dungeon_info.into()),
                    chapter_type_nums: chapter_type_nums.clone(),
                },
            )
            .await?;
        }
    }
    let (map_ids, elements) = dungeons::reconcile_map_progression(state.db, player_id).await?;
    if !map_ids.is_empty() {
        send_push(
            state,
            player_id,
            CmdId::ChapterMapUpdatePushCmd,
            ChapterMapUpdatePush { map_ids },
        )
        .await?;
    }
    if !elements.is_empty() {
        send_push(
            state,
            player_id,
            CmdId::ChapterMapElementUpdatePushCmd,
            ChapterMapElementUpdatePush { elements },
        )
        .await?;
    }

    Ok(GmResponse::ok_data(
        format!("unlocked dungeon {target}"),
        serde_json::json!({
            "completedEpisodes": completed_episode_ids,
            "passedPrerequisiteEpisodes": completed_episode_ids,
            "finishedTrails": trails.finished_element_ids,
            "finishedStories": finished_story_ids,
            "unlockedOpenIds": unlocked_open_ids,
        }),
    ))
}

async fn grant(state: &'static AppState, player_id: i64, args: &[&str]) -> Result<GmResponse> {
    if args.len() != 3 {
        anyhow::bail!(
            "usage: material <type> <id> <amount> or give <item|currency|exp|hero|skin|cloth|clothExp|equip|power|building|package|specialBlock|antique|insight> <id> <amount>"
        );
    }

    let kind = MaterialKind::parse(args[0])
        .ok_or_else(|| anyhow::anyhow!("unknown material type '{}'", args[0]))?;
    let id = parse_positive(args[1], "material id")?;
    let amount = parse_positive(args[2], "amount")?;

    // College has its own bag and update protocol. Sending these IDs through
    // ItemChangePush would populate the ordinary inventory without granting
    // usable College resources.
    if kind == MaterialKind::Item && state.tables.college_item.get(id).is_some() {
        return grant_college_item(state, player_id, id, amount).await;
    }

    let mut data = GrantData {
        user_id: player_id,
        rewards: vec![RewardData {
            r#type: kind.id(),
            id,
            amount,
        }],
        ..Default::default()
    };

    match kind {
        MaterialKind::Item => {
            if let Some(item) = state.tables.item.get(id)
                && crate::logic::inventory::is_item_expired(
                    &item.expire_time,
                    common::time::ServerTime::now_ms(),
                )
            {
                anyhow::bail!("物品 {id} 已于 {} 过期，背包不会显示", item.expire_time);
            }
            let model = UserItemModel::new(player_id, (*state.db).clone());
            data.changed_item_ids = model.create_items(vec![(id as u32, amount)]).await?;
        }
        MaterialKind::Currency => {
            let model = UserCurrencyModel::new(player_id, (*state.db).clone());
            data.changed_currency_ids = model
                .create_currencies(&[(id, amount)])
                .await?
                .into_iter()
                .map(|(id, _)| id)
                .collect();
        }
        MaterialKind::PlayerExp => {
            let applied = reward::RewardManager::new(player_id)
                .apply(
                    state.db,
                    reward::RewardSet {
                        player_exp: amount,
                        ..Default::default()
                    },
                )
                .await?;
            data.merge_rewards(applied);
        }
        MaterialKind::Hero => {
            let model = UserHeroModel::new(player_id, (*state.db).clone());
            for _ in 0..amount {
                if model.has_hero(id).await? {
                    let duplicate_count = model.add_hero_duplicate(id).await?;
                    let rewards = reward::hero_duplicate_rewards(id, duplicate_count)?;
                    let applied = reward::RewardManager::new(player_id)
                        .apply(state.db, rewards)
                        .await?;
                    data.merge_rewards(applied);
                } else {
                    model.create_hero(id).await?;
                }
            }
            data.changed_hero_ids.push(id);
        }
        MaterialKind::Skin => {
            let model = UserHeroModel::new(player_id, (*state.db).clone());
            if model.unlock_skin(id).await? {
                data.changed_skin_ids.push(id);
                if let Some(skin) = state.tables.skin.get(id)
                    && model.has_hero(skin.character_id).await?
                {
                    data.changed_hero_ids.push(skin.character_id);
                }
            }
        }
        MaterialKind::PlayerCloth
        | MaterialKind::PlayerClothExp
        | MaterialKind::Building
        | MaterialKind::SpecialBlock
        | MaterialKind::Antique => {
            data.merge_rewards(grant_collectible(state, player_id, kind, id, amount).await?);
        }
        MaterialKind::Equipment => {
            data.changed_equip_ids =
                equipment::add_equipments(state.db, player_id, &[(id, amount)]).await?;
        }
        MaterialKind::PowerItem => {
            let model = UserItemModel::new(player_id, (*state.db).clone());
            data.changed_power_item_ids = model.create_power_items(vec![(id, amount)]).await?;
        }
        MaterialKind::BlockPackage => {
            block_packages::add_block_package(state.db, player_id, id).await?;
        }
        MaterialKind::InsightItem => {
            let model = UserItemModel::new(player_id, (*state.db).clone());
            data.changed_insight_item_ids = model.create_insight_items(vec![(id, amount)]).await?;
        }
    }

    send_material_push(state, data.user_id, data.rewards.iter().cloned()).await?;
    send_snapshot_pushes(state, &data).await?;

    Ok(GmResponse::ok_data(
        format!("granted {amount} of {}#{id} to {player_id}", kind.id()),
        data,
    ))
}

async fn grant_college_item(
    state: &'static AppState,
    player_id: i64,
    id: i32,
    amount: i32,
) -> Result<GmResponse> {
    let grant = crate::logic::college::grant_item(state.db, player_id, id, amount).await?;
    if !grant.pushes.pushs.is_empty() {
        send_push(state, player_id, CmdId::CollegePushsCmd, grant.pushes).await?;
    }
    Ok(GmResponse::ok_data(
        format!(
            "仙境物品 {id}：实际发放 {}，当前 {}/{}（请求 {}）",
            grant.added, grant.quantity, grant.limit, grant.requested
        ),
        serde_json::json!({
            "scope": "college", "userId": player_id, "itemId": grant.item_id,
            "requestedAmount": grant.requested, "grantedAmount": grant.added,
            "quantity": grant.quantity, "limit": grant.limit,
        }),
    ))
}

async fn grant_collectible(
    state: &AppState,
    player_id: i64,
    kind: MaterialKind,
    id: i32,
    amount: i32,
) -> Result<reward::AppliedRewards> {
    let mut rewards = reward::RewardSet::default();
    let in_catalog = || collectible_rows(kind).iter().any(|row| row.id == id);
    let (quantity_query, limit, destination) = match kind {
        MaterialKind::Building => (
            "SELECT COUNT(*) FROM user_buildings WHERE user_id = ? AND define_id = ?",
            state.tables.room_building.get(id).map(|row| row.num_limit),
            &mut rewards.room_buildings,
        ),
        MaterialKind::PlayerCloth => (
            "SELECT 1 FROM user_cloths WHERE user_id = ? AND cloth_id = ?",
            in_catalog().then_some(1),
            &mut rewards.player_cloths,
        ),
        MaterialKind::PlayerClothExp => (
            "SELECT exp FROM user_cloths WHERE user_id = ? AND cloth_id = ?",
            in_catalog().then_some(i32::MAX),
            &mut rewards.player_cloth_exp,
        ),
        MaterialKind::SpecialBlock => (
            "SELECT 1 FROM user_special_blocks WHERE user_id = ? AND block_id = ?",
            in_catalog().then_some(1),
            &mut rewards.special_blocks,
        ),
        MaterialKind::Antique => (
            "SELECT 1 FROM user_antiques WHERE user_id = ? AND antique_id = ?",
            state.tables.antique.get(id).map(|_| 1),
            &mut rewards.antiques,
        ),
        _ => anyhow::bail!("unsupported collectible {}", kind.label()),
    };
    let limit = limit.ok_or_else(|| anyhow::anyhow!("unknown {} {id}", kind.label()))?;

    // Check ownership and apply the grant in the same transaction. Unique
    // unlocks otherwise silently succeed on conflict and emit a false gain.
    let mut tx = state.db.begin().await?;
    let owned = sqlx::query_scalar::<_, i64>(quantity_query)
        .bind(player_id)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .unwrap_or_default();
    anyhow::ensure!(
        owned <= i64::from(limit) - i64::from(amount),
        "{} {id} has a limit of {limit}, already owned {owned}",
        kind.label()
    );
    destination.push((id, amount));
    let applied = reward::RewardManager::new(player_id)
        .apply_in_transaction(&mut tx, state.db, rewards)
        .await?;
    tx.commit().await?;
    Ok(applied)
}

async fn send_material_push(
    state: &'static AppState,
    player_id: i64,
    rewards: impl IntoIterator<Item = RewardData>,
) -> Result<()> {
    let data_list = rewards
        .into_iter()
        .filter_map(|reward| {
            let kind = reward::RewardMaterialType::from_i32(reward.r#type)?;
            Some(MaterialData {
                materil_type: Some(kind.id()),
                materil_id: Some(reward.id as u32),
                quantity: Some(reward.amount),
            })
        })
        .collect::<Vec<_>>();
    if !data_list.is_empty() {
        send_push(
            state,
            player_id,
            CmdId::MaterialChangePushCmd,
            MaterialChangePush {
                data_list,
                get_approach: None,
            },
        )
        .await?;
    }
    Ok(())
}

async fn send_snapshot_pushes(state: &'static AppState, data: &GrantData) -> Result<()> {
    let mut changed_items = Vec::new();
    for item_id in &data.changed_item_ids {
        if let Some(item) = items::get_item(state.db, data.user_id, *item_id as u32).await? {
            changed_items.push(item.into());
        }
    }

    let batches = crate::logic::inventory::InventoryManager::new(data.user_id)
        .item_snapshots(
            state.db,
            Vec::new(),
            data.changed_power_item_ids.clone(),
            data.changed_insight_item_ids.clone(),
        )
        .await?;

    send_item_push(
        state,
        data.user_id,
        changed_items,
        batches.power_items,
        batches
            .insight_items
            .into_iter()
            .filter(|item| item.quantity.unwrap_or_default() > 0)
            .collect(),
    )
    .await?;

    let mut block_package_ids = HashSet::new();
    for reward in data
        .rewards
        .iter()
        .filter(|reward| MaterialKind::from_raw(reward.r#type) == Some(MaterialKind::BlockPackage))
        .filter(|reward| block_package_ids.insert(reward.id))
    {
        let packages = block_packages::get_block_packages(state.db, data.user_id)
            .await?
            .into_iter()
            .filter(|package| package.block_package_id == reward.id)
            .map(Into::into)
            .collect();
        send_push(
            state,
            data.user_id,
            CmdId::BlockPackageGainPushCmd,
            BlockPackageGainPush {
                block_packages: packages,
            },
        )
        .await?;
    }

    let mut change_currency = Vec::new();
    for currency_id in &data.changed_currency_ids {
        if let Some(currency) =
            currencies::get_currency(state.db, data.user_id, *currency_id).await?
        {
            change_currency.push(currency.into());
        }
    }

    if !change_currency.is_empty() {
        send_push(
            state,
            data.user_id,
            CmdId::CurrencyChangePushCmd,
            CurrencyChangePush { change_currency },
        )
        .await?;
    }

    let mut equips = Vec::new();
    for equip_uid in &data.changed_equip_ids {
        equips.push(
            equipment::get_equipment_by_uid(state.db, data.user_id, *equip_uid)
                .await?
                .into(),
        );
    }

    if !equips.is_empty() {
        send_push(
            state,
            data.user_id,
            CmdId::EquipUpdatePushCmd,
            EquipUpdatePush { equips },
        )
        .await?;
    }

    let hero_updates = crate::logic::hero::HeroManager::new(data.user_id)
        .snapshots(state.db, data.changed_hero_ids.iter().copied())
        .await?;

    if !hero_updates.is_empty() {
        send_push(
            state,
            data.user_id,
            CmdId::HeroHeroUpdatePushCmd,
            HeroUpdatePush {
                hero_updates,
                hide_hero_uids: Vec::new(),
            },
        )
        .await?;
        let player_card = crate::logic::profile::ProfileManager::new(data.user_id)
            .card_info(state.db)
            .await?;
        send_push(
            state,
            data.user_id,
            CmdId::PlayerCardInfoPushCmd,
            PlayerCardInfoPush {
                player_card_info: player_card.player_card_info,
            },
        )
        .await?;
    }

    for skin_id in &data.changed_skin_ids {
        send_push(
            state,
            data.user_id,
            CmdId::HeroSkinGainPushCmd,
            HeroSkinGainPush {
                skin_id: Some(*skin_id),
                first_gain: Some(true),
                get_approach: None,
            },
        )
        .await?;
    }

    if data.player_info_changed {
        send_push(
            state,
            data.user_id,
            CmdId::PlayerInfoPushCmd,
            crate::logic::profile::ProfileManager::new(data.user_id)
                .snapshot(state.db)
                .await?,
        )
        .await?;
    }
    if !data.cloth_updates.is_empty() {
        send_push(
            state,
            data.user_id,
            CmdId::ClothUpdatePushCmd,
            sonettobuf::ClothUpdatePush {
                update_infos: Some(PlayerClothInfo {
                    clothes: data.cloth_updates.clone(),
                }),
            },
        )
        .await?;
    }
    if !data.building_infos.is_empty() {
        send_push(
            state,
            data.user_id,
            CmdId::BuildingGainPushCmd,
            sonettobuf::BuildingGainPush {
                building_infos: data.building_infos.clone(),
            },
        )
        .await?;
    }
    if !data.special_blocks.is_empty() {
        send_push(
            state,
            data.user_id,
            CmdId::GainSpecialBlockPushCmd,
            sonettobuf::GainSpecialBlockPush {
                special_blocks: data.special_blocks.clone(),
            },
        )
        .await?;
    }
    if !data.antiques.is_empty() {
        send_push(
            state,
            data.user_id,
            CmdId::AntiqueUpdatePushCmd,
            sonettobuf::AntiqueUpdatePush {
                antiques: data.antiques.clone(),
            },
        )
        .await?;
    }

    Ok(())
}

async fn send_item_push(
    state: &'static AppState,
    player_id: i64,
    items: Vec<sonettobuf::Item>,
    power_items: Vec<sonettobuf::PowerItem>,
    insight_items: Vec<sonettobuf::InsightItem>,
) -> Result<()> {
    if items.is_empty() && power_items.is_empty() && insight_items.is_empty() {
        return Ok(());
    }

    send_push(
        state,
        player_id,
        CmdId::ItemChangePushCmd,
        ItemChangePush {
            items,
            power_items,
            insight_items,
            expire_items: Vec::new(),
            talent_items: Vec::new(),
        },
    )
    .await
}

async fn send_push<M: Message>(
    state: &'static AppState,
    player_id: i64,
    cmd_id: CmdId,
    message: M,
) -> Result<()> {
    let Some(sender) = state.get_session_sender(player_id) else {
        return Ok(());
    };

    let down_tag = state.reserve_down_tag().await;
    sender
        .send(CommandPacket::Push {
            cmd_id,
            body: message.encode_to_vec(),
            down_tag,
        })
        .await
        .map_err(|err| anyhow::anyhow!("failed to send MUIP push: {err}"))
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct GrantData {
    user_id: i64,
    rewards: Vec<RewardData>,
    changed_item_ids: Vec<i32>,
    changed_power_item_ids: Vec<i32>,
    changed_insight_item_ids: Vec<i32>,
    changed_currency_ids: Vec<i32>,
    changed_hero_ids: Vec<i32>,
    changed_skin_ids: Vec<i32>,
    changed_equip_ids: Vec<i64>,
    cloth_updates: Vec<PlayerCloth>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    building_infos: Vec<sonettobuf::BuildingInfo>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    special_blocks: Vec<i32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    antiques: Vec<sonettobuf::AntiqueInfo>,
    player_info_changed: bool,
}

impl GrantData {
    fn merge_rewards(&mut self, rewards: reward::AppliedRewards) {
        self.player_info_changed |= rewards.player_info_changed;
        self.changed_item_ids
            .extend(rewards.item_ids.into_iter().map(|id| id as i32));
        self.changed_power_item_ids.extend(rewards.power_item_ids);
        self.changed_insight_item_ids
            .extend(rewards.insight_item_ids);
        self.changed_currency_ids
            .extend(rewards.currency_ids.into_iter().map(|(id, _)| id));
        self.changed_hero_ids.extend(rewards.hero_ids);
        self.changed_skin_ids
            .extend(rewards.skin_gains.into_iter().map(|skin| skin.skin_id));
        self.changed_equip_ids.extend(rewards.equip_uids);
        self.cloth_updates.extend(rewards.cloth_updates);
        self.building_infos.extend(
            rewards
                .room_buildings
                .into_iter()
                .map(sonettobuf::BuildingInfo::from),
        );
        self.special_blocks.extend(
            rewards
                .special_blocks
                .into_iter()
                .map(|block| block.block_id),
        );
        self.antiques.extend(rewards.antiques);
    }

    fn deduplicate(&mut self) {
        self.changed_item_ids.sort_unstable();
        self.changed_item_ids.dedup();
        self.changed_power_item_ids.sort_unstable();
        self.changed_power_item_ids.dedup();
        self.changed_insight_item_ids.sort_unstable();
        self.changed_insight_item_ids.dedup();
        self.changed_currency_ids.sort_unstable();
        self.changed_currency_ids.dedup();
        self.changed_hero_ids.sort_unstable();
        self.changed_hero_ids.dedup();
        self.changed_skin_ids.sort_unstable();
        self.changed_skin_ids.dedup();
        self.changed_equip_ids.sort_unstable();
        self.changed_equip_ids.dedup();
        self.special_blocks.sort_unstable();
        self.special_blocks.dedup();
        self.antiques.sort_unstable_by_key(|row| row.antique_id);
        self.antiques.dedup_by_key(|row| row.antique_id);
        let mut cloth_ids = HashSet::new();
        self.cloth_updates.reverse();
        self.cloth_updates
            .retain(|cloth| cloth_ids.insert(cloth.cloth_id));
        self.cloth_updates.reverse();
    }
}

#[derive(Clone, Debug, Serialize)]
struct RewardData {
    r#type: i32,
    id: i32,
    amount: i32,
}

#[derive(Debug, Serialize)]
pub struct CatalogType {
    r#type: i32,
    name: &'static str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogEntry {
    r#type: i32,
    id: i32,
    name: String,
    name_zh: String,
    raw_name: String,
    language_key: String,
    rare: i32,
    expires_at: String,
    expired: bool,
    hidden: bool,
}

#[derive(Debug, Serialize)]
struct CatalogResponse {
    types: Vec<CatalogType>,
    items: Vec<CatalogEntry>,
    total: usize,
    offset: usize,
}

#[derive(Debug, Serialize)]
struct DungeonCatalog {
    chapters: Vec<DungeonCatalogChapter>,
    episodes: Vec<DungeonCatalogEpisode>,
}

#[derive(Debug, Serialize)]
struct DungeonCatalogChapter {
    id: i32,
    name: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DungeonCatalogEpisode {
    id: i32,
    chapter_id: i32,
    name: String,
}

#[derive(Debug, Serialize)]
struct HeroUpgradeCatalog {
    heroes: Vec<HeroUpgradeEntry>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct HeroUpgradeEntry {
    id: i32,
    name: String,
    rank: i32,
    level: i32,
    resonance: i32,
    max_resonance: i32,
    ranks: Vec<HeroUpgradeRank>,
    destiny_rank: i32,
    destiny_level: i32,
    max_destiny_rank: i32,
    destiny_stones: Vec<HeroUpgradeDestinyStone>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct HeroUpgradeRank {
    rank: i32,
    level_offset: i32,
    max_level: i32,
}

#[derive(Debug, Serialize)]
struct HeroUpgradeDestinyStone {
    id: i32,
    name: String,
    unlocked: bool,
}

async fn build_hero_upgrade_catalog(
    state: &AppState,
    player_id: i64,
) -> Result<HeroUpgradeCatalog> {
    let exists = sqlx::query_scalar::<_, i64>("SELECT 1 FROM users WHERE id = ?")
        .bind(player_id)
        .fetch_optional(state.db)
        .await?;
    if exists.is_none() {
        anyhow::bail!("player `{player_id}` was not found");
    }

    let tables = state.tables;
    let mut heroes = Vec::new();
    for hero in UserHeroModel::new(player_id, (*state.db).clone())
        .get_all_heroes()
        .await?
    {
        let hero_id = hero.record.hero_id;
        let character = tables
            .character
            .get(hero_id)
            .ok_or_else(|| anyhow::anyhow!("hero {hero_id} has no character config"))?;
        let mut rank_rows = tables
            .character_rank
            .iter()
            .filter(|row| row.hero_id == hero_id)
            .collect::<Vec<_>>();
        rank_rows.sort_unstable_by_key(|row| row.rank);
        let mut level_offset = 0;
        let mut ranks = Vec::with_capacity(rank_rows.len());
        for row in rank_rows {
            let level_limit = tables
                .character_rank_level_limit(hero_id, row.rank)
                .ok_or_else(|| {
                    anyhow::anyhow!("hero {hero_id} rank {} has no level limit", row.rank)
                })?;
            ranks.push(HeroUpgradeRank {
                rank: row.rank - 1,
                level_offset,
                max_level: level_limit - level_offset,
            });
            level_offset = level_limit;
        }
        let rank = hero.record.rank - 1;
        let current_offset = ranks
            .iter()
            .find(|entry| entry.rank == rank)
            .map(|entry| entry.level_offset)
            .ok_or_else(|| {
                anyhow::anyhow!("hero {hero_id} has no rank {} config", hero.record.rank)
            })?;
        let max_resonance = tables
            .character_talent
            .iter()
            .filter(|row| row.hero_id == hero_id)
            .map(|row| row.talent_id)
            .max()
            .ok_or_else(|| anyhow::anyhow!("hero {hero_id} has no character_talent config"))?;
        let raw_name = if character.name_eng.is_empty() {
            &character.name
        } else {
            &character.name_eng
        };
        let destiny_stones = if crate::logic::hero::destiny_available(
            hero_id,
            hero.record.rank,
            hero.record.level,
        ) {
            crate::logic::hero::destiny_stones(hero_id)
                .into_iter()
                .filter_map(|stone_id| {
                    let stone = tables.character_destiny_stone_cost(stone_id)?;
                    Some(HeroUpgradeDestinyStone {
                        id: stone_id,
                        name: bilingual_name(tables, &stone.name, &stone.name),
                        unlocked: hero.destiny_stone_unlocks.contains(&stone_id),
                    })
                })
                .collect()
        } else {
            Vec::new()
        };
        let max_destiny_rank = tables
            .character_destiny(hero_id)
            .and_then(|destiny| {
                tables
                    .character_destiny_slots
                    .iter()
                    .filter(|slot| slot.slots_id == destiny.slots_id)
                    .map(|slot| slot.stage)
                    .max()
            })
            .unwrap_or_default();
        heroes.push(HeroUpgradeEntry {
            id: hero_id,
            name: bilingual_name(tables, &character.name, raw_name),
            rank,
            level: (hero.record.level - current_offset).max(1),
            resonance: hero.record.talent,
            max_resonance,
            ranks,
            destiny_rank: hero.record.destiny_rank,
            destiny_level: hero.record.destiny_level,
            max_destiny_rank,
            destiny_stones,
        });
    }
    heroes.sort_unstable_by_key(|hero| hero.id);

    Ok(HeroUpgradeCatalog { heroes })
}

async fn material_catalog(state: &AppState, query: MaterialQuery) -> Result<CatalogResponse> {
    let Some(kind) = query.r#type.and_then(MaterialKind::from_raw) else {
        return Ok(CatalogResponse {
            types: catalog_types(),
            items: Vec::new(),
            total: 0,
            offset: 0,
        });
    };

    let owned_skins = if kind == MaterialKind::Skin && query.unowned_only.unwrap_or(false) {
        match query.player_uid {
            Some(player_id) => Some(
                UserHeroModel::new(player_id, (*state.db).clone())
                    .get_skins()
                    .await?
                    .into_iter()
                    .collect::<HashSet<_>>(),
            ),
            None => None,
        }
    } else {
        None
    };
    let materials = entries_for_kind(state.tables, kind, owned_skins.as_ref());
    Ok(catalog_page(materials, &query))
}

fn catalog_page(mut materials: Vec<CatalogEntry>, query: &MaterialQuery) -> CatalogResponse {
    let q = query.q.as_deref().unwrap_or("").trim().to_lowercase();
    if !q.is_empty() {
        materials.retain(|entry| {
            entry.id.to_string().contains(&q)
                || [
                    &entry.name,
                    &entry.name_zh,
                    &entry.raw_name,
                    &entry.language_key,
                ]
                .iter()
                .any(|text| text.to_lowercase().contains(&q))
        });
    }

    // A stable order is important for separately requested pages, even for hash-backed tables.
    materials.sort_unstable_by_key(|entry| entry.id);
    let total = materials.len();
    let offset = query.offset.unwrap_or_default().min(total);
    let limit = query.limit.unwrap_or(200).min(1000);
    CatalogResponse {
        types: catalog_types(),
        items: materials.into_iter().skip(offset).take(limit).collect(),
        total,
        offset,
    }
}

fn catalog_types() -> Vec<CatalogType> {
    [
        MaterialKind::Item,
        MaterialKind::Currency,
        MaterialKind::PlayerExp,
        MaterialKind::Hero,
        MaterialKind::Skin,
        MaterialKind::PlayerCloth,
        MaterialKind::PlayerClothExp,
        MaterialKind::Equipment,
        MaterialKind::PowerItem,
        MaterialKind::Building,
        MaterialKind::BlockPackage,
        MaterialKind::SpecialBlock,
        MaterialKind::Antique,
        MaterialKind::InsightItem,
    ]
    .into_iter()
    .filter(|kind| match kind {
        MaterialKind::PlayerCloth | MaterialKind::PlayerClothExp | MaterialKind::SpecialBlock => {
            !collectible_rows(*kind).is_empty()
        }
        _ => true,
    })
    .map(|kind| CatalogType {
        r#type: kind.id(),
        name: kind.label(),
    })
    .collect()
}

// The 3.9 client has separate catalogs for the available player clothes and
// special blocks. Neither is loaded by GameDB. The cloth_level table also
// includes IDs that do not appear in the list of unlockable clothes.
#[derive(serde::Deserialize)]
struct CollectibleRow {
    id: i32,
    name: String,
    #[serde(default)]
    rare: i32,
}

fn collectible_table_directory() -> std::path::PathBuf {
    #[cfg(not(test))]
    {
        common::excel_data_directory().clone()
    }
    #[cfg(test)]
    {
        std::env::var_os("ENIGMA_BATTLE_DATA_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/excel2json")
            })
    }
}

fn collectible_rows(kind: MaterialKind) -> &'static [CollectibleRow] {
    use std::sync::OnceLock;

    static CLOTHS: OnceLock<Vec<CollectibleRow>> = OnceLock::new();
    static BLOCKS: OnceLock<Vec<CollectibleRow>> = OnceLock::new();
    let (cache, table) = match kind {
        MaterialKind::PlayerCloth | MaterialKind::PlayerClothExp => (&CLOTHS, "cloth"),
        MaterialKind::SpecialBlock => (&BLOCKS, "special_block"),
        _ => return &[],
    };
    cache.get_or_init(|| {
        let path = collectible_table_directory().join(format!("{table}.json"));
        let load = || -> Result<Vec<CollectibleRow>> {
            let file = std::fs::File::open(&path)?;
            let (name, rows): (String, Vec<CollectibleRow>) =
                serde_json::from_reader(std::io::BufReader::new(file))?;
            anyhow::ensure!(name == table, "expected {table}, got {name}");
            Ok(rows)
        };
        load().unwrap_or_else(|err| {
            warn!("Cannot load MUIP catalog {}: {err}", path.display());
            Vec::new()
        })
    })
}

fn entries_for_kind(
    tables: &config::GameDB,
    kind: MaterialKind,
    owned_skins: Option<&HashSet<i32>>,
) -> Vec<CatalogEntry> {
    match kind {
        MaterialKind::PlayerCloth | MaterialKind::PlayerClothExp | MaterialKind::SpecialBlock => {
            collectible_rows(kind)
                .iter()
                .map(|row| catalog_entry(tables, kind, row.id, &row.name, row.rare))
                .collect()
        }
        MaterialKind::Building => tables
            .room_building
            .iter()
            .map(|row| catalog_entry(tables, kind, row.id, &row.name, row.rare))
            .collect(),
        MaterialKind::Antique => tables
            .antique
            .iter()
            .map(|row| catalog_entry(tables, kind, row.id, &row.name, 0))
            .collect(),
        MaterialKind::Item => tables
            .item
            .iter()
            .map(|row| catalog_entry(tables, kind, row.id, &row.name, row.rare))
            .collect(),
        MaterialKind::Currency => tables
            .currency
            .iter()
            .map(|row| catalog_entry(tables, kind, row.id, &row.name, row.rare))
            .collect(),
        MaterialKind::BlockPackage => tables
            .block_package
            .iter()
            .map(|row| catalog_entry(tables, kind, row.id, &row.name, row.rare))
            .collect(),
        MaterialKind::PlayerExp => vec![catalog_entry(tables, kind, 1, "Player EXP", 0)],
        MaterialKind::Hero => tables
            .character
            .iter()
            .map(|row| {
                let raw_name = if row.name_eng.is_empty() {
                    &row.name
                } else {
                    &row.name_eng
                };
                catalog_entry(tables, kind, row.id, raw_name, row.rare)
            })
            .collect(),
        MaterialKind::Skin => tables
            .skin
            .iter()
            .filter(|row| is_premium_hero_skin(tables, row))
            .filter(|row| !owned_skins.is_some_and(|owned| owned.contains(&row.id)))
            .map(|row| {
                let raw_name = if row.name_eng.is_empty() {
                    &row.name
                } else {
                    &row.name_eng
                };
                catalog_entry(tables, kind, row.id, raw_name, row.rare)
            })
            .collect(),
        MaterialKind::Equipment => tables
            .equip
            .iter()
            .map(|row| {
                let raw_name = if row.name_en.is_empty() {
                    &row.name
                } else {
                    &row.name_en
                };
                catalog_entry(tables, kind, row.id, raw_name, row.rare)
            })
            .collect(),
        MaterialKind::PowerItem => tables
            .power_item
            .iter()
            .map(|row| catalog_entry(tables, kind, row.id, &row.name, row.rare))
            .collect(),
        MaterialKind::InsightItem => tables
            .insight_item
            .iter()
            .map(|row| catalog_entry(tables, kind, row.id, &row.name, row.rare))
            .collect(),
    }
}

fn is_premium_hero_skin(tables: &config::GameDB, skin: &config::skin::Skin) -> bool {
    let Some(character) = tables.character.get(skin.character_id) else {
        return false;
    };

    skin.character_id == character.id && !matches!(skin.id % 100, 1 | 2)
}

fn catalog_entry(
    tables: &config::GameDB,
    kind: MaterialKind,
    id: i32,
    raw_name: &str,
    rare: i32,
) -> CatalogEntry {
    // For names with a separate English field, preserve that alias and the localization key.
    let key = match kind {
        MaterialKind::Hero => tables.character.get(id).map(|row| row.name.as_str()),
        MaterialKind::Skin => tables.skin.get(id).map(|row| row.name.as_str()),
        MaterialKind::Equipment => tables.equip.get(id).map(|row| row.name.as_str()),
        _ => None,
    }
    .unwrap_or(raw_name);
    let item = (kind == MaterialKind::Item)
        .then(|| tables.item.get(id))
        .flatten();
    let expires_at = item.map_or("", |row| row.expire_time.as_str());
    CatalogEntry {
        r#type: kind.id(),
        id,
        name: resolve_name(tables, raw_name),
        name_zh: chinese_name(key),
        raw_name: raw_name.to_string(),
        language_key: key.to_string(),
        rare,
        expires_at: expires_at.to_string(),
        expired: crate::logic::inventory::is_item_expired(
            expires_at,
            common::time::ServerTime::now_ms(),
        ),
        hidden: item.is_some_and(|row| row.is_show == 0),
    }
}

fn chinese_name(key: &str) -> String {
    // The standard server package only contains language_en. Embed just the GM name subset.
    static NAMES: std::sync::LazyLock<std::collections::HashMap<&str, String>> =
        std::sync::LazyLock::new(|| {
            serde_json::from_str(include_str!("../res/muip_names_zh.json"))
                .expect("invalid MUIP name index")
        });
    clean_name(NAMES.get(key).map(String::as_str).unwrap_or_default())
}

fn bilingual_name(tables: &config::GameDB, key: &str, raw_name: &str) -> String {
    let zh = chinese_name(key);
    let en = resolve_name(tables, raw_name);
    if zh.is_empty() {
        en
    } else if en.is_empty() || en == zh || en.starts_with("language_") {
        zh
    } else {
        format!("{zh} · {en}")
    }
}

fn resolve_name(tables: &config::GameDB, raw_name: &str) -> String {
    let resolved = tables.language_en.get(raw_name).unwrap_or(raw_name);

    clean_name(resolved)
}

fn clean_name(value: &str) -> String {
    let mut cleaned = String::with_capacity(value.len());
    let mut in_tag = false;
    for ch in value.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            '\r' | '\n' if !in_tag => cleaned.push(' '),
            _ if !in_tag => cleaned.push(ch),
            _ => {}
        }
    }
    cleaned.trim().to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
enum MaterialKind {
    Item = 1,
    Currency = 2,
    PlayerExp = 3,
    Hero = 4,
    Skin = 5,
    PlayerCloth = 7,
    PlayerClothExp = 8,
    Equipment = 9,
    PowerItem = 10,
    Building = 11,
    BlockPackage = 13,
    SpecialBlock = 14,
    Antique = 18,
    InsightItem = 24,
}

impl MaterialKind {
    fn parse(value: &str) -> Option<Self> {
        if let Ok(raw) = value.parse::<i32>() {
            return Self::from_raw(raw);
        }

        match value.to_ascii_lowercase().as_str() {
            "item" | "items" => Some(Self::Item),
            "currency" | "currencies" | "coin" => Some(Self::Currency),
            "exp" | "playerexp" => Some(Self::PlayerExp),
            "hero" | "heroes" => Some(Self::Hero),
            "skin" | "skins" => Some(Self::Skin),
            "cloth" | "playercloth" => Some(Self::PlayerCloth),
            "clothexp" | "playerclothexp" => Some(Self::PlayerClothExp),
            "equip" | "equipment" | "psychube" | "psychubes" => Some(Self::Equipment),
            "power" | "poweritem" => Some(Self::PowerItem),
            "building" | "roombuilding" => Some(Self::Building),
            "blockpackage" | "package" => Some(Self::BlockPackage),
            "specialblock" => Some(Self::SpecialBlock),
            "antique" | "antiques" => Some(Self::Antique),
            "insight" | "insightitem" => Some(Self::InsightItem),
            _ => None,
        }
    }

    fn from_raw(raw: i32) -> Option<Self> {
        match raw {
            raw if raw == Self::Item as i32 => Some(Self::Item),
            raw if raw == Self::Currency as i32 => Some(Self::Currency),
            raw if raw == Self::PlayerExp as i32 => Some(Self::PlayerExp),
            raw if raw == Self::Hero as i32 => Some(Self::Hero),
            raw if raw == Self::Skin as i32 => Some(Self::Skin),
            raw if raw == Self::PlayerCloth as i32 => Some(Self::PlayerCloth),
            raw if raw == Self::PlayerClothExp as i32 => Some(Self::PlayerClothExp),
            raw if raw == Self::Equipment as i32 => Some(Self::Equipment),
            raw if raw == Self::PowerItem as i32 => Some(Self::PowerItem),
            raw if raw == Self::Building as i32 => Some(Self::Building),
            raw if raw == Self::BlockPackage as i32 => Some(Self::BlockPackage),
            raw if raw == Self::SpecialBlock as i32 => Some(Self::SpecialBlock),
            raw if raw == Self::Antique as i32 => Some(Self::Antique),
            raw if raw == Self::InsightItem as i32 => Some(Self::InsightItem),
            _ => None,
        }
    }

    fn id(self) -> i32 {
        self as i32
    }

    fn label(self) -> &'static str {
        match self {
            Self::Item => "item",
            Self::Currency => "currency",
            Self::PlayerExp => "playerExp",
            Self::Hero => "hero",
            Self::Skin => "heroSkin",
            Self::PlayerCloth => "playerCloth",
            Self::PlayerClothExp => "playerClothExp",
            Self::Equipment => "equipment",
            Self::PowerItem => "powerItem",
            Self::Building => "building",
            Self::BlockPackage => "blockPackage",
            Self::SpecialBlock => "specialBlock",
            Self::Antique => "antique",
            Self::InsightItem => "insightItem",
        }
    }
}

fn parse_positive(value: &str, label: &str) -> Result<i32> {
    let parsed = value.parse::<i32>()?;
    if parsed <= 0 {
        anyhow::bail!("invalid {label} '{value}'");
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::{
        MaterialKind, build_hero_upgrade_catalog, dungeon_catalog, entries_for_kind,
        is_premium_hero_skin, unlock_dungeon,
    };
    use crate::net::app::AppState;
    use database::models::game::heros::UserHeroModel;
    use std::collections::HashSet;

    #[test]
    fn collectible_catalog_lists_player_clothes_buildings_special_blocks_and_antiques() {
        config::init(super::collectible_table_directory().to_str().unwrap()).unwrap();
        let tables = config::configs::get();
        let types = super::catalog_types();
        for (number, alias, sample) in [
            (7, "cloth", 7),
            (8, "clothExp", 6),
            (11, "building", 13901),
            (14, "specialBlock", 91003),
            (18, "antique", 3851001),
        ] {
            let kind = MaterialKind::from_raw(number).unwrap();
            assert_eq!(MaterialKind::parse(alias), Some(kind));
            assert!(types.iter().any(|entry| entry.r#type == number));
            let entries = entries_for_kind(tables, kind, None);
            let entry = entries.iter().find(|entry| entry.id == sample).unwrap();
            assert_eq!(entry.r#type, number);
            assert!(!entry.name.is_empty() && !entry.name.starts_with("language_"));
            assert!(!entry.name_zh.is_empty());
            if matches!(number, 7 | 8) {
                // cloth_level also contains IDs 3, 4, 5 and 10.
                assert!(!entries.iter().any(|row| row.id == 3));
            }
        }
    }

    #[tokio::test]
    async fn collectible_grants_persist_push_actual_records_and_reject_invalid_requests() {
        use crate::net::outbound::CommandPacket;
        use database::db::game::{antiques, block_packages, buildings, cloths};
        use sonettobuf::{
            AntiqueUpdatePush, BuildingGainPush, ClothUpdatePush, CmdId, GainSpecialBlockPush,
            MaterialChangePush, prost::Message,
        };
        use tokio::sync::mpsc;

        fn receive<M: Message + Default>(
            rx: &mut mpsc::Receiver<CommandPacket>,
            expected: CmdId,
        ) -> M {
            let CommandPacket::Push { cmd_id, body, .. } = rx.try_recv().unwrap() else {
                panic!("expected a push");
            };
            assert_eq!(cmd_id, expected);
            M::decode(body.as_slice()).unwrap()
        }

        config::init(super::collectible_table_directory().to_str().unwrap()).unwrap();
        let db = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        database::run_migrations(&db).await.unwrap();
        sqlx::query(
            "INSERT INTO users (id, username, created_at, updated_at)
             VALUES (41, 'gm-collections', 0, 0)",
        )
        .execute(&db)
        .await
        .unwrap();
        let state = Box::leak(Box::new(AppState::new(db, config::configs::get())));
        let (sender, mut rx) = mpsc::channel(32);
        state.register_session(41, sender);

        for (command, kind, id, amount) in [
            ("give cloth 7 1", 7, 7, 1),
            ("material 8 7 37", 8, 7, 37),
            ("give building 5001 2", 11, 5001, 2),
            ("material 14 91002 1", 14, 91002, 1),
            ("give antique 3851001 1", 18, 3851001, 1),
        ] {
            let response = super::run_command(state, 41, command).await.unwrap();
            assert_eq!(response.retcode, 0);
            let push: MaterialChangePush = receive(&mut rx, CmdId::MaterialChangePushCmd);
            assert_eq!(push.data_list.len(), 1);
            let change = &push.data_list[0];
            assert_eq!(change.materil_type, Some(kind));
            assert_eq!(change.materil_id, Some(id));
            assert_eq!(change.quantity, Some(amount));
            match kind {
                7 | 8 => {
                    let push: ClothUpdatePush = receive(&mut rx, CmdId::ClothUpdatePushCmd);
                    let owned = cloths::get_all(state.db, 41).await.unwrap();
                    assert_eq!(owned.len(), 1);
                    assert_eq!(owned[0].cloth_id, Some(7));
                    assert_eq!(owned[0].exp, Some(if kind == 7 { 0 } else { 37 }));
                    assert_eq!(push.update_infos.unwrap().clothes, owned);
                }
                11 => {
                    let push: BuildingGainPush = receive(&mut rx, CmdId::BuildingGainPushCmd);
                    let owned = buildings::get_user_buildings(state.db, 41).await.unwrap();
                    assert_eq!(owned.len(), 2);
                    assert_eq!(push.building_infos.len(), 2);
                    assert_ne!(owned[0].uid, owned[1].uid);
                    for (building, info) in owned.iter().zip(push.building_infos) {
                        assert_eq!(info.uid, Some(building.uid));
                        assert_eq!(info.define_id, Some(5001));
                    }
                }
                14 => {
                    let push: GainSpecialBlockPush =
                        receive(&mut rx, CmdId::GainSpecialBlockPushCmd);
                    let owned = block_packages::get_special_blocks(state.db, 41)
                        .await
                        .unwrap();
                    assert_eq!(owned.len(), 1);
                    assert_eq!(owned[0].block_id, 91002);
                    assert_eq!(push.special_blocks, vec![91002]);
                }
                18 => {
                    let push: AntiqueUpdatePush = receive(&mut rx, CmdId::AntiqueUpdatePushCmd);
                    let owned = antiques::get_user_antiques(state.db, 41).await.unwrap();
                    assert_eq!(owned.len(), 1);
                    assert_eq!(owned[0].antique_id, 3851001);
                    assert_eq!(push.antiques[0].antique_id, Some(3851001));
                }
                _ => unreachable!(),
            }
        }
        for command in [
            "give cloth 3 1",
            "give cloth 7 1",
            "give clothExp 7 2147483647",
            "give building 5001 1",
            "give building 13901 2",
            "give specialBlock 91002 1",
            "give specialBlock 91003 2",
            "give antique 3851001 1",
            "give antique 7777777 1",
        ] {
            assert!(
                super::run_command(state, 41, command).await.is_err(),
                "{command}"
            );
        }
        assert!(rx.try_recv().is_err());
        let clothes = cloths::get_all(state.db, 41).await.unwrap();
        let buildings = buildings::get_user_buildings(state.db, 41).await.unwrap();
        assert_eq!(clothes[0].exp, Some(37));
        assert_eq!(buildings.len(), 2);
    }

    #[test]
    fn dungeon_catalog_lists_story_and_resource_episodes() {
        let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
        let _ = config::init(&data_dir);
        let data = dungeon_catalog().data.unwrap();
        let chapters = data["chapters"].as_array().unwrap();
        let episodes = data["episodes"].as_array().unwrap();

        assert!(!chapters.is_empty());
        assert!(!chapters.iter().any(|chapter| chapter["id"] == 201));
        assert!(episodes.iter().any(|episode| episode["id"] == 10102));
        assert!(episodes.iter().any(|episode| episode["id"] == 40101));
    }

    #[tokio::test]
    async fn dungeon_unlock_response_preserves_completed_episode_alias() {
        let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
        let _ = config::init(&data_dir);
        let pool = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        database::run_migrations(&pool).await.unwrap();
        sqlx::query(
            "INSERT INTO users (id, username, created_at, updated_at)
             VALUES (37, 'dungeon-unlock', 0, 0)",
        )
        .execute(&pool)
        .await
        .unwrap();
        database::db::game::player_infos::create_player_info(&pool, 37, 0)
            .await
            .unwrap();
        let state = Box::leak(Box::new(AppState::new(pool, config::configs::get())));

        let response = unlock_dungeon(state, 37, &["unlock", "stage", "40106"])
            .await
            .unwrap();
        let data = response.data.unwrap();

        assert_eq!(
            data["completedEpisodes"],
            data["passedPrerequisiteEpisodes"]
        );
        assert!(
            data["completedEpisodes"]
                .as_array()
                .unwrap()
                .iter()
                .any(|episode_id| *episode_id == 40106)
        );
    }

    #[test]
    fn catalog_paginates_all_items_and_preserves_localized_search() {
        let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
        let _ = config::init(&data_dir);
        let tables = config::configs::get();
        let page = |kind, text: &str, offset| {
            super::catalog_page(
                entries_for_kind(tables, kind, None),
                &super::MaterialQuery {
                    q: Some(text.to_string()),
                    limit: Some(200),
                    offset: Some(offset),
                    ..Default::default()
                },
            )
        };
        let expected: HashSet<_> = tables.item.iter().map(|row| row.id).collect();
        let mut seen = HashSet::new();
        while seen.len() < expected.len() {
            let response = page(MaterialKind::Item, "", seen.len());
            assert_eq!(response.total, expected.len());
            assert_eq!(response.offset, seen.len());
            assert!(!response.items.is_empty());
            for item in response.items {
                assert!(seen.insert(item.id));
            }
        }
        assert_eq!(seen, expected);
        assert!(page(MaterialKind::Item, "", usize::MAX).items.is_empty());
        for (kind, id, zh, en) in [
            (
                MaterialKind::Item,
                133156,
                "赫多涅的造像",
                "Artifice of Hedone",
            ),
            (
                MaterialKind::Item,
                133157,
                "纳西索斯的造像",
                "artifice OF narcissus",
            ),
            (MaterialKind::Item, 111102, "锐利尖针", " Sharp Needle "),
            (MaterialKind::Currency, 3901, "一叶欢呼", "Confetti Strip"),
            (MaterialKind::Hero, 3157, "纳西索斯", "Narcissus"),
            (
                MaterialKind::Equipment,
                1576,
                "拢于心潮间",
                "Tides Held Within",
            ),
        ] {
            let result = page(kind, &id.to_string(), 0);
            let first = &result.items[0];
            assert_eq!(first.id, id);
            assert_eq!(first.name_zh, zh);
            for term in [zh, en, first.language_key.as_str()] {
                assert!(
                    page(kind, term, 0).items.iter().any(|row| row.id == id),
                    "missing {term} for {id}"
                );
            }
        }
    }

    #[test]
    fn version4_muip_catalog_has_chinese_names_for_every_localized_entry() {
        let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
        config::init(&data_dir).unwrap();
        let tables = config::configs::get();
        for kind in [
            MaterialKind::Item,
            MaterialKind::Currency,
            MaterialKind::Hero,
            MaterialKind::Skin,
            MaterialKind::Equipment,
            MaterialKind::Building,
            MaterialKind::BlockPackage,
            MaterialKind::Antique,
            MaterialKind::PowerItem,
            MaterialKind::InsightItem,
            MaterialKind::PlayerCloth,
            MaterialKind::SpecialBlock,
        ] {
            let page = super::catalog_page(
                entries_for_kind(tables, kind, None),
                &super::MaterialQuery {
                    limit: Some(1000),
                    ..Default::default()
                },
            );
            assert!(page.items.windows(2).all(|pair| pair[0].id < pair[1].id));
            for entry in page.items {
                if entry.language_key.starts_with("language_")
                    && entry.language_key != "language_10000001"
                {
                    assert!(
                        !entry.name_zh.is_empty(),
                        "missing Chinese name for {}: {}",
                        entry.id,
                        entry.language_key
                    );
                }
            }
        }
        for (id, zh) in [
            (1577, "立于风暴脊"),
            (1578, "宿命之向背"),
            (1579, "灵知当齐一"),
        ] {
            let row = entries_for_kind(tables, MaterialKind::Equipment, None)
                .into_iter()
                .find(|entry| entry.id == id)
                .unwrap();
            assert_eq!(row.name_zh, zh);
        }
    }

    #[tokio::test]
    async fn version4_muip_owned_hero_catalog_sorts_ids_and_localizes_reveries() {
        let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
        config::init(&data_dir).unwrap();
        let pool = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        database::run_migrations(&pool).await.unwrap();
        sqlx::query("INSERT INTO users (id, username, created_at, updated_at) VALUES (1, 'muip-version4', 0, 0)").execute(&pool).await.unwrap();
        let heroes = UserHeroModel::new(1, pool.clone());
        for id in [3163, 3158, 3066, 3155] {
            heroes.create_hero(id).await.unwrap();
        }
        heroes.set_rank_and_level(3066, 4, 150).await.unwrap();
        let state = AppState::new(pool, config::configs::get());
        let catalog = build_hero_upgrade_catalog(&state, 1).await.unwrap();
        assert_eq!(
            catalog
                .heroes
                .iter()
                .map(|hero| hero.id)
                .collect::<Vec<_>>(),
            vec![3066, 3155, 3158, 3163]
        );
        assert!(catalog.heroes[1].name.contains("狩勋女巫红弩箭"));
        assert!(catalog.heroes[3].name.contains("格林杜尔"));
        assert!(
            catalog.heroes[0].destiny_stones[0]
                .name
                .contains("不曾为世界整除")
        );
    }

    #[tokio::test]
    async fn version4_muip_skin_grant_refreshes_the_owned_hero_wardrobe() {
        use sonettobuf::{CmdId, HeroUpdatePush, prost::Message};
        let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
        config::init(&data_dir).unwrap();
        let db = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        database::run_migrations(&db).await.unwrap();
        sqlx::query("INSERT INTO users (id, username, created_at, updated_at) VALUES (1, 'gm-wardrobe', 0, 0)").execute(&db).await.unwrap();
        UserHeroModel::new(1, db.clone())
            .create_hero(3155)
            .await
            .unwrap();
        let state = Box::leak(Box::new(AppState::new(db, config::configs::get())));
        let (sender, mut receiver) = tokio::sync::mpsc::channel(32);
        state.register_session(1, sender);
        super::grant(state, 1, &["5", "315503", "1"]).await.unwrap();
        let mut refreshed = false;
        while let Ok(packet) = receiver.try_recv() {
            if let crate::net::outbound::CommandPacket::Push {
                cmd_id: CmdId::HeroHeroUpdatePushCmd,
                body,
                ..
            } = packet
            {
                let update = HeroUpdatePush::decode(&*body).unwrap();
                let hero = update
                    .hero_updates
                    .iter()
                    .find(|hero| hero.hero_id == 3155)
                    .unwrap();
                assert!(
                    hero.skin_info_list
                        .iter()
                        .any(|skin| skin.skin == Some(315503))
                );
                refreshed = true;
            }
        }
        assert!(refreshed);
    }

    #[tokio::test]
    async fn gm_grants_current_items_and_currencies_and_rejects_expired_items() {
        let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
        let _ = config::init(&data_dir);
        let pool = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        database::run_migrations(&pool).await.unwrap();
        sqlx::query(
            "INSERT INTO users (id, username, created_at, updated_at)
             VALUES (39, 'gm-materials', 0, 0)",
        )
        .execute(&pool)
        .await
        .unwrap();
        let items = super::UserItemModel::new(39, pool.clone());
        let currencies = super::UserCurrencyModel::new(39, pool.clone());
        let state = Box::leak(Box::new(AppState::new(pool, config::configs::get())));
        for id in [
            111102, 111103, 111104, 111009, 620104, 620105, 133156, 133157, 793901,
        ] {
            super::grant(state, 39, &["1", &id.to_string(), "3"])
                .await
                .unwrap();
            assert_eq!(items.get_item(id).await.unwrap().unwrap().quantity, 3);
        }
        for id in 3901..=3905 {
            super::grant(state, 39, &["2", &id.to_string(), "5"])
                .await
                .unwrap();
            assert_eq!(
                currencies.get_currency(id).await.unwrap().unwrap().quantity,
                5
            );
        }
        let expired = entries_for_kind(state.tables, MaterialKind::Item, None)
            .into_iter()
            .find(|item| item.expired)
            .unwrap();
        let args = ["1", &expired.id.to_string(), "1"];
        assert!(super::grant(state, 39, &args).await.is_err());
        assert!(items.get_item(expired.id as u32).await.unwrap().is_none());
    }

    #[test]
    fn hero_skin_catalog_excludes_basic_and_insight_skins() {
        let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
        let _ = config::init(&data_dir);
        let tables = config::configs::get();
        let first_skin_id = tables
            .skin
            .iter()
            .find(|skin| is_premium_hero_skin(tables, skin))
            .unwrap()
            .id;
        let owned = HashSet::from([first_skin_id]);

        let all = entries_for_kind(tables, MaterialKind::Skin, None);
        let unowned = entries_for_kind(tables, MaterialKind::Skin, Some(&owned));

        assert!(all.iter().all(|entry| {
            tables
                .skin
                .get(entry.id)
                .is_some_and(|skin| is_premium_hero_skin(tables, skin))
        }));
        assert!(all.iter().any(|entry| entry.id == first_skin_id));
        assert!(!unowned.iter().any(|entry| entry.id == first_skin_id));
    }

    #[tokio::test]
    async fn hero_upgrade_catalog_reports_only_owned_current_progression() {
        let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
        let _ = config::init(&data_dir);
        let pool = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        database::run_migrations(&pool).await.unwrap();
        sqlx::query(
            "INSERT INTO users (id, username, created_at, updated_at)
             VALUES (31, 'hero-upgrade-catalog', 0, 0)",
        )
        .execute(&pool)
        .await
        .unwrap();
        let heroes = UserHeroModel::new(31, pool.clone());
        heroes.create_hero(3003).await.unwrap();
        heroes.create_hero(3052).await.unwrap();
        heroes.set_rank_and_level(3003, 3, 75).await.unwrap();
        heroes.set_rank_and_level(3052, 4, 150).await.unwrap();
        sqlx::query("UPDATE heroes SET talent = 5 WHERE user_id = 31 AND hero_id = 3003")
            .execute(&pool)
            .await
            .unwrap();
        let state = AppState::new(pool, config::configs::get());

        let catalog = build_hero_upgrade_catalog(&state, 31).await.unwrap();

        assert_eq!(catalog.heroes.len(), 2);
        let hero = catalog.heroes.iter().find(|hero| hero.id == 3003).unwrap();
        assert_eq!(
            (hero.id, hero.rank, hero.level, hero.resonance),
            (3003, 2, 5, 5)
        );
        assert_eq!(
            hero.ranks
                .iter()
                .map(|rank| (rank.rank, rank.level_offset, rank.max_level))
                .collect::<Vec<_>>(),
            vec![(0, 0, 30), (1, 30, 40), (2, 70, 50), (3, 120, 60)]
        );
        assert!(hero.destiny_stones.is_empty());
        let destiny_hero = catalog.heroes.iter().find(|hero| hero.id == 3052).unwrap();
        assert_eq!(
            (
                destiny_hero.destiny_rank,
                destiny_hero.destiny_level,
                destiny_hero.max_destiny_rank,
            ),
            (0, 0, 4)
        );
        assert_eq!(destiny_hero.destiny_stones.len(), 1);
        assert_eq!(destiny_hero.destiny_stones[0].id, 305201);
        assert!(!destiny_hero.destiny_stones[0].unlocked);
    }
}

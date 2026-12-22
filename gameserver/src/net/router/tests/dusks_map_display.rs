use super::*;
use logic::rouge::{
    RougeManager,
    bag::RunBag,
    map::{LayerMap, MapNode},
};
use sonettobuf::{
    FightGroup, ReconnectFightReply, ReconnectFightRequest, RougeBuyGoodsReply,
    RougeBuyGoodsRequest, RougeChoiceEventReply, RougeChoiceEventRequest, RougeEndShopEventReply,
    RougeEndShopEventRequest, RougeInMapItemUpdatePush, RougeLeaveMiddleLayerReply,
    RougeLeaveMiddleLayerRequest, RougeRecruitHeroRequest, RougeRoundMoveReply,
    RougeRoundMoveRequest, RougeSelectDropReply, RougeSelectDropRequest,
    RougeSelectLostCollectionReply, RougeSelectLostCollectionRequest, StartDungeonReply,
    StartDungeonRequest,
};

async fn fixture(
    event: i32,
) -> (
    SqlitePool,
    ConnectionContext,
    mpsc::Receiver<CommandPacket>,
    i32,
    i32,
) {
    let data_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("data/excel2json");
    let _ = config::init(data_dir.to_str().unwrap());
    let db = SqlitePool::connect("sqlite::memory:").await.unwrap();
    database::run_migrations(&db).await.unwrap();
    let player = 93007_i64;
    sqlx::query("INSERT INTO users (id, username, created_at, updated_at) VALUES (?, 'dusks-display', 0, 0)")
        .bind(player).execute(&db).await.unwrap();
    sqlx::query("INSERT INTO heroes (uid, user_id, hero_id, create_time, level, exp, rank, breakthrough, skin, faith, active_skill_level, ex_skill_level) VALUES (1, ?, 3003, 0, 1, 0, 1, 0, 0, 0, 1, 0)")
        .bind(player).execute(&db).await.unwrap();
    let manager = RougeManager::new(player);
    manager
        .select_difficulty(&db, 1, 1, &[], false)
        .await
        .unwrap();
    manager.select_style(&db, 1, 1).await.unwrap();
    manager.select_heroes(&db, 1, &[3003], 0).await.unwrap();
    let run = database::db::game::rouge::get_run(&db, player, 1)
        .await
        .unwrap()
        .unwrap();
    let mut graph: LayerMap = serde_json::from_str(&run.graph).unwrap();
    let next_id = graph.node(run.node_id).unwrap().next[0];
    let next = graph
        .nodes
        .iter_mut()
        .find(|node| node.node_id == next_id)
        .unwrap();
    next.event_id = event;
    next.node_type = configs::get().rouge_event(event).unwrap().r#type;
    sqlx::query("UPDATE user_rouge_run SET graph = ? WHERE user_id = ? AND season = 1")
        .bind(serde_json::to_string(&graph).unwrap())
        .bind(player)
        .execute(&db)
        .await
        .unwrap();
    manager
        .round_move(&db, 1, run.layer_id, next_id)
        .await
        .unwrap();

    let state = Box::leak(Box::new(AppState::new(db.clone(), configs::get())));
    let (sender, receiver) = mpsc::channel(64);
    let mut ctx = ConnectionContext::new(sender, state);
    ctx.player = Some(Player::new(player, PlayerState::new(player, 0)));
    (db, ctx, receiver, run.layer_id, next_id)
}

async fn send<M: Message>(
    ctx: &mut ConnectionContext,
    receiver: &mut mpsc::Receiver<CommandPacket>,
    command: CmdId,
    message: M,
) -> Vec<CommandPacket> {
    let mut data = Vec::new();
    message.encode(&mut data).unwrap();
    dispatch_command(
        ctx,
        ClientPacket {
            sequence: 1,
            cmd_id: command as i16,
            up_tag: 12,
            data,
        }
        .encode(),
    )
    .await
    .unwrap();
    let mut result = Vec::new();
    while let Ok(packet) = receiver.try_recv() {
        result.push(packet);
    }
    assert!(
        result
            .iter()
            .any(|packet| matches!(packet, CommandPacket::Reply {
        cmd_id, result_code: 0, ..
    } if *cmd_id == command)),
        "missing success reply for {command:?}"
    );
    result
}

fn reply<'a>(packets: &'a [CommandPacket], command: CmdId) -> &'a [u8] {
    packets
        .iter()
        .find_map(|packet| match packet {
            CommandPacket::Reply { cmd_id, body, .. } if *cmd_id == command => {
                Some(body.as_slice())
            }
            _ => None,
        })
        .unwrap()
}

fn popup_ids(packets: &[CommandPacket]) -> Vec<Vec<i32>> {
    packets
        .iter()
        .filter_map(|packet| match packet {
            CommandPacket::Push {
                cmd_id: CmdId::RougeInMapItemUpdatePushCmd,
                body,
                ..
            } => {
                let push = RougeInMapItemUpdatePush::decode(body.as_slice()).unwrap();
                assert_eq!(push.season, Some(1));
                Some(push.collection_id)
            }
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn safe_zone_barter_requests_stock_and_delivers_a_purchase() {
    let (db, mut ctx, mut receiver, _, _) = fixture(105030).await;
    let run = database::db::game::rouge::get_run(&db, 93007, 1)
        .await
        .unwrap()
        .unwrap();
    let mut details = logic::rouge::flow::details(&run);
    details.outside_genius = Some(vec![201]);
    sqlx::query("UPDATE user_rouge_run SET map_type=2,middle_layer_id=111,layer_id=111,position_index=1,interactive_index=-1,battle_interactive='',middle_state='',details=? WHERE user_id=93007 AND season=1")
        .bind(serde_json::to_string(&details).unwrap()).execute(&db).await.unwrap();

    let select = |selection| sonettobuf::RougePieceTalkSelectRequest {
        season: Some(1),
        layer: Some(111),
        middle_layer: Some(111),
        index: Some(1),
        select: Some(selection),
    };
    let trigger = |packets: &[CommandPacket]| {
        let reply = sonettobuf::RougePieceTalkSelectReply::decode(reply(
            packets,
            CmdId::RougePieceTalkSelectCmd,
        ))
        .unwrap();
        let piece = reply
            .map
            .unwrap()
            .middle_layer_info
            .unwrap()
            .piece_info
            .into_iter()
            .find(|piece| piece.index == Some(1))
            .unwrap();
        serde_json::from_str::<serde_json::Value>(piece.trigger_str.as_deref().unwrap()).unwrap()
    };

    // The captured client first chooses the exchange menu, then the barter.
    let menu = send(
        &mut ctx,
        &mut receiver,
        CmdId::RougePieceTalkSelectCmd,
        select(1001),
    )
    .await;
    assert!(trigger(&menu).get("repairShopCollections").is_none());
    let shop = send(
        &mut ctx,
        &mut receiver,
        CmdId::RougePieceTalkSelectCmd,
        select(1002),
    )
    .await;
    let trigger = trigger(&shop);
    let stock = trigger["repairShopCollections"].as_object().unwrap();
    assert_eq!(stock.len(), 3);
    assert_eq!(
        trigger["curBoughtRepairShopCollections"],
        serde_json::json!([])
    );
    let id: i32 = stock.keys().next().unwrap().parse().unwrap();

    // Switching to the other choice changes the server-side selected ID;
    // reopening cached shop stock on the client does not send another select.
    send(
        &mut ctx,
        &mut receiver,
        CmdId::RougePieceTalkSelectCmd,
        select(1003),
    )
    .await;
    let purchase = send(
        &mut ctx,
        &mut receiver,
        CmdId::RougeRepairShopBuyCmd,
        sonettobuf::RougeRepairShopBuyRequest {
            season: Some(1),
            collection_id: Some(id),
        },
    )
    .await;
    let result =
        sonettobuf::RougeRepairShopBuyReply::decode(reply(&purchase, CmdId::RougeRepairShopBuyCmd))
            .unwrap();
    let trigger: serde_json::Value =
        serde_json::from_str(result.piece_info.unwrap().trigger_str.as_deref().unwrap()).unwrap();
    assert_eq!(
        trigger["curBoughtRepairShopCollections"],
        serde_json::json!([id])
    );
    assert!(
        popup_ids(&purchase)
            .iter()
            .flatten()
            .any(|&item| item == id)
    );
    let run = database::db::game::rouge::get_run(&db, 93007, 1)
        .await
        .unwrap()
        .unwrap();
    let bag: RunBag = serde_json::from_str(&run.bag).unwrap();
    assert!(bag.items.iter().any(|item| item.item_id == id));
}

#[tokio::test]
async fn treasure_choice_popups_and_saved_items_match_each_category() {
    for (choice, category) in [
        (10510101, 103),
        (10510102, 104),
        (10510103, 102),
        (10510104, 101),
    ] {
        let (db, mut ctx, mut receiver, layer, node) = fixture(105030).await;
        let packets = send(
            &mut ctx,
            &mut receiver,
            CmdId::RougeChoiceEventCmd,
            RougeChoiceEventRequest {
                season: Some(1),
                layer: Some(layer),
                node_id: Some(node),
                event_id: Some(105030),
                choice_id: Some(choice),
            },
        )
        .await;
        let popups = popup_ids(&packets);
        assert_eq!(popups.len(), 1);
        assert_eq!(popups[0].len(), 1);
        let id = popups[0][0];
        assert_eq!(
            logic::rouge::artifact_rules::collection_category(id),
            Some(category)
        );
        let run = database::db::game::rouge::get_run(&db, 93007, 1)
            .await
            .unwrap()
            .unwrap();
        let bag: RunBag = serde_json::from_str(&run.bag).unwrap();
        assert!(bag.items.iter().any(|item| item.item_id == id));
    }
}

#[tokio::test]
async fn placing_and_removing_generator_pushes_gun_energy_and_activation() {
    use logic::rouge::bag::BagItem;
    let (db, mut ctx, mut receiver, _, _) = fixture(105030).await;
    let bag = RunBag {
        rows: 8,
        cols: 8,
        uid_counter: 2,
        items: vec![
            BagItem {
                uid: 1,
                item_id: 8320811,
                row: -1,
                col: -1,
                rotation: 0,
                holes: vec![],
                hole_ids: vec![],
            },
            BagItem {
                uid: 2,
                item_id: 8310815,
                row: 2,
                col: 3,
                rotation: 0,
                holes: vec![],
                hole_ids: vec![],
            },
        ],
    };
    sqlx::query("UPDATE user_rouge_run SET bag = ? WHERE user_id = 93007 AND season = 1")
        .bind(serde_json::to_string(&bag).unwrap())
        .execute(&db)
        .await
        .unwrap();
    let activated = send(
        &mut ctx,
        &mut receiver,
        CmdId::RougeAddToBarCmd,
        sonettobuf::RougeAddToBarRequest {
            season: Some(1),
            target_id: Some(1),
            rotation: Some(0),
            pos: Some(sonettobuf::RougeBagPos {
                row: Some(2),
                col: Some(0),
            }),
        },
    )
    .await;
    let get_update = |packets: &[CommandPacket]| {
        packets
            .iter()
            .find_map(|packet| match packet {
                CommandPacket::Push {
                    cmd_id: CmdId::RougeItemLayoutEffectUpdatePushCmd,
                    body,
                    ..
                } => Some(
                    sonettobuf::RougeItemLayoutEffectUpdatePush::decode(body.as_slice()).unwrap(),
                ),
                _ => None,
            })
            .unwrap()
            .updates
            .into_iter()
            .find(|item| item.id == Some(2))
            .unwrap()
    };
    let update = get_update(&activated);
    assert!(update.base_effects.contains(&9));
    let attr = update.attr.unwrap();
    let index = attr.attr_ids.iter().position(|id| *id == 1003).unwrap();
    assert_eq!(attr.attr_vals[index], 4);
    assert_eq!(update.relations[0].true_guids, vec![1]);

    let removed = send(
        &mut ctx,
        &mut receiver,
        CmdId::RougeRemoveFromBarCmd,
        sonettobuf::RougeRemoveFromBarRequest {
            season: Some(1),
            id: Some(1),
        },
    )
    .await;
    let update = get_update(&removed);
    assert!(!update.base_effects.contains(&9));
    let attr = update.attr.unwrap();
    let index = attr.attr_ids.iter().position(|id| *id == 1003).unwrap();
    assert_eq!(attr.attr_vals[index], 0);
}

fn assert_no_full_rouge_info(packets: &[CommandPacket]) {
    assert!(
        !packets.iter().any(|packet| matches!(
            packet,
            CommandPacket::Push {
                cmd_id: CmdId::RougeInfoPushCmd,
                ..
            }
        )),
        "rebuilding RougeInfo resets the open warehouse page"
    );
}

fn layout_updates(packets: &[CommandPacket]) -> Vec<sonettobuf::RougeItemLayoutEffectUpdate> {
    packets
        .iter()
        .filter_map(|packet| match packet {
            CommandPacket::Push {
                cmd_id: CmdId::RougeItemLayoutEffectUpdatePushCmd,
                body,
                ..
            } => Some(
                sonettobuf::RougeItemLayoutEffectUpdatePush::decode(body.as_slice())
                    .unwrap()
                    .updates,
            ),
            _ => None,
        })
        .flatten()
        .collect()
}

#[tokio::test]
async fn golden_firefly_updates_its_range_highlight_when_a_disk_is_moved() {
    use logic::rouge::bag::BagItem;
    let (db, mut ctx, mut receiver, _, _) = fixture(105030).await;
    let item = |uid, item_id, row, col| BagItem {
        uid,
        item_id,
        row,
        col,
        rotation: 0,
        holes: vec![],
        hole_ids: vec![],
    };
    let bag = RunBag {
        rows: 8,
        cols: 8,
        uid_counter: 5,
        items: vec![
            item(1, 8320408, 3, 3),
            item(2, 8140401, 2, 3),
            item(3, 8140401, 2, 4),
            item(4, 8140401, 3, 2),
            item(5, 8140401, -1, -1),
        ],
    };
    sqlx::query("UPDATE user_rouge_run SET bag = ? WHERE user_id = 93007 AND season = 1")
        .bind(serde_json::to_string(&bag).unwrap())
        .execute(&db)
        .await
        .unwrap();
    let activated = send(
        &mut ctx,
        &mut receiver,
        CmdId::RougeAddToBarCmd,
        sonettobuf::RougeAddToBarRequest {
            season: Some(1),
            target_id: Some(5),
            rotation: Some(0),
            pos: Some(sonettobuf::RougeBagPos {
                row: Some(4),
                col: Some(2),
            }),
        },
    )
    .await;
    assert_no_full_rouge_info(&activated);
    let update = layout_updates(&activated)
        .into_iter()
        .find(|item| item.id == Some(1))
        .unwrap();
    assert_eq!(update.base_effects, vec![0, 1]);
    let removed = send(
        &mut ctx,
        &mut receiver,
        CmdId::RougeRemoveFromBarCmd,
        sonettobuf::RougeRemoveFromBarRequest {
            season: Some(1),
            id: Some(5),
        },
    )
    .await;
    assert_no_full_rouge_info(&removed);
    let update = layout_updates(&removed)
        .into_iter()
        .find(|item| item.id == Some(1))
        .unwrap();
    assert_eq!(update.base_effects, vec![0]);
}

#[tokio::test]
async fn warehouse_placement_keeps_other_pages_and_refreshes_non_electric_values() {
    use logic::rouge::bag::BagItem;
    let (db, mut ctx, mut receiver, _, _) = fixture(105030).await;
    let mut bag = RunBag {
        rows: 8,
        cols: 8,
        items: vec![],
        uid_counter: 11,
    };
    for uid in 1..=10 {
        bag.items.push(BagItem {
            uid,
            item_id: 8140401,
            row: -1,
            col: -1,
            rotation: 0,
            holes: vec![],
            hole_ids: vec![],
        });
    }
    bag.items.push(BagItem {
        uid: 11,
        item_id: 8310212,
        row: 2,
        col: 2,
        rotation: 0,
        holes: vec![],
        hole_ids: vec![],
    });
    sqlx::query("UPDATE user_rouge_run SET bag = ? WHERE user_id = 93007 AND season = 1")
        .bind(serde_json::to_string(&bag).unwrap())
        .execute(&db)
        .await
        .unwrap();
    let packets = send(
        &mut ctx,
        &mut receiver,
        CmdId::RougeAddToBarCmd,
        sonettobuf::RougeAddToBarRequest {
            season: Some(1),
            target_id: Some(1),
            rotation: Some(0),
            pos: Some(sonettobuf::RougeBagPos {
                row: Some(0),
                col: Some(0),
            }),
        },
    )
    .await;
    assert_no_full_rouge_info(&packets);
    let removed = packets
        .iter()
        .find_map(|packet| match packet {
            CommandPacket::Push {
                cmd_id: CmdId::RougeRemoveItemWarehousePushCmd,
                body,
                ..
            } => Some(sonettobuf::RougeRemoveItemWarehousePush::decode(body.as_slice()).unwrap()),
            _ => None,
        })
        .unwrap();
    assert_eq!(removed.ids, vec![1]);
    let added = packets
        .iter()
        .find_map(|packet| match packet {
            CommandPacket::Push {
                cmd_id: CmdId::RougeAddItemBagPushCmd,
                body,
                ..
            } => Some(sonettobuf::RougeAddItemBagPush::decode(body.as_slice()).unwrap()),
            _ => None,
        })
        .unwrap();
    assert_eq!(added.layouts[0].item.as_ref().unwrap().id, Some(1));
    let update = layout_updates(&packets)
        .into_iter()
        .find(|item| item.id == Some(11))
        .unwrap();
    let attr = update.attr.unwrap();
    let index = attr.attr_ids.iter().position(|id| *id == 1002).unwrap();
    assert_eq!(
        attr.attr_vals[index], 4,
        "placing a disk updates other artefact expressions"
    );
    let saved = database::db::game::rouge::get_run(&db, 93007, 1)
        .await
        .unwrap()
        .unwrap();
    let saved: RunBag = serde_json::from_str(&saved.bag).unwrap();
    assert_eq!(
        saved
            .items
            .iter()
            .filter(|item| !RunBag::is_placed(item))
            .count(),
        9
    );
    assert!(RunBag::is_placed(
        saved.items.iter().find(|item| item.uid == 1).unwrap()
    ));

    let returned = send(
        &mut ctx,
        &mut receiver,
        CmdId::RougeRemoveFromBarCmd,
        sonettobuf::RougeRemoveFromBarRequest {
            season: Some(1),
            id: Some(1),
        },
    )
    .await;
    assert_no_full_rouge_info(&returned);
    let update = layout_updates(&returned)
        .into_iter()
        .find(|item| item.id == Some(11))
        .unwrap();
    let attr = update.attr.unwrap();
    let index = attr.attr_ids.iter().position(|id| *id == 1002).unwrap();
    assert_eq!(attr.attr_vals[index], 0);

    let placed = send(
        &mut ctx,
        &mut receiver,
        CmdId::RougeOneKeyAddToBarCmd,
        sonettobuf::RougeOneKeyAddToBarRequest { season: Some(1) },
    )
    .await;
    assert_no_full_rouge_info(&placed);
    let cleared = send(
        &mut ctx,
        &mut receiver,
        CmdId::RougeOneKeyRemoveFromBarCmd,
        sonettobuf::RougeOneKeyRemoveFromBarRequest { season: Some(1) },
    )
    .await;
    assert_no_full_rouge_info(&cleared);
}

#[tokio::test]
async fn inlay_and_demount_use_incremental_updates_and_keep_energy() {
    use logic::rouge::bag::BagItem;
    let (db, mut ctx, mut receiver, _, _) = fixture(105030).await;
    let bag = RunBag {
        rows: 8,
        cols: 8,
        uid_counter: 3,
        items: vec![
            BagItem {
                uid: 1,
                item_id: 8320811,
                row: 2,
                col: 0,
                rotation: 0,
                holes: vec![],
                hole_ids: vec![],
            },
            BagItem {
                uid: 2,
                item_id: 8310815,
                row: 2,
                col: 3,
                rotation: 0,
                holes: vec![0, 0],
                hole_ids: vec![0, 0],
            },
            BagItem {
                uid: 3,
                item_id: 8140801,
                row: -1,
                col: -1,
                rotation: 0,
                holes: vec![],
                hole_ids: vec![],
            },
        ],
    };
    sqlx::query("UPDATE user_rouge_run SET bag = ? WHERE user_id = 93007 AND season = 1")
        .bind(serde_json::to_string(&bag).unwrap())
        .execute(&db)
        .await
        .unwrap();
    let mounted = send(
        &mut ctx,
        &mut receiver,
        CmdId::RougeInlayCmd,
        sonettobuf::RougeInlayRequest {
            season: Some(1),
            target_id: Some(2),
            hold_id: Some(0),
            consume_id: Some(3),
        },
    )
    .await;
    assert_no_full_rouge_info(&mounted);
    let item = sonettobuf::RougeInlayReply::decode(reply(&mounted, CmdId::RougeInlayCmd))
        .unwrap()
        .item
        .unwrap();
    assert_eq!(item.hold_ids[0], 3);
    let update = layout_updates(&mounted)
        .into_iter()
        .find(|item| item.id == Some(2))
        .unwrap();
    assert!(update.base_effects.contains(&9));
    let attr = update.attr.unwrap();
    for (key, expected) in [(1002, 10), (1003, 4)] {
        let index = attr.attr_ids.iter().position(|id| *id == key).unwrap();
        assert_eq!(attr.attr_vals[index], expected);
    }
    let demounted = send(
        &mut ctx,
        &mut receiver,
        CmdId::RougeDemountCmd,
        sonettobuf::RougeDemountRequest {
            season: Some(1),
            target_id: Some(2),
            hold_id: Some(0),
        },
    )
    .await;
    assert_no_full_rouge_info(&demounted);
    let item = sonettobuf::RougeDemountReply::decode(reply(&demounted, CmdId::RougeDemountCmd))
        .unwrap()
        .item
        .unwrap();
    assert_eq!(item.hold_ids[0], 0);
    let update = layout_updates(&demounted)
        .into_iter()
        .find(|item| item.id == Some(2))
        .unwrap();
    assert!(update.base_effects.contains(&9));
    let attr = update.attr.unwrap();
    let index = attr.attr_ids.iter().position(|id| *id == 1002).unwrap();
    assert_eq!(attr.attr_vals[index], 0);
}

fn assert_map_is_owned_by_reply(packets: &[CommandPacket], command: CmdId) {
    let reply_index = packets
        .iter()
        .position(|packet| {
            matches!(packet, CommandPacket::Reply {
        cmd_id, result_code: 0, ..
    } if *cmd_id == command)
        })
        .unwrap();
    let mut saw_run_info = false;
    for packet in &packets[..reply_index] {
        match packet {
            CommandPacket::Push {
                cmd_id: CmdId::RougeInfoPushCmd,
                body,
                ..
            } => {
                let info = sonettobuf::RougeInfoPush::decode(body.as_slice())
                    .unwrap()
                    .rouge_info
                    .unwrap();
                assert!(
                    info.map_info.is_none(),
                    "a full map was pushed ahead of {command:?}"
                );
                assert!(info.bag.is_some() && info.warehouse.is_some() && info.team_info.is_some());
                saw_run_info = true;
            }
            CommandPacket::Push {
                cmd_id: CmdId::RougeLayerMapInfoPushCmd,
                ..
            } => {
                panic!("a map update was pushed ahead of {command:?}");
            }
            _ => {}
        }
    }
    assert!(
        saw_run_info,
        "run inventory and team should remain synchronized"
    );
}

#[tokio::test]
async fn discovery_reward_pushes_display_and_exposes_the_next_node() {
    let (db, mut ctx, mut receiver, layer, node_id) = fixture(106151).await;
    let phase = send(
        &mut ctx,
        &mut receiver,
        CmdId::RougeChoiceEventCmd,
        RougeChoiceEventRequest {
            season: Some(1),
            layer: Some(layer),
            node_id: Some(node_id),
            event_id: Some(106151),
            choice_id: Some(10615101),
        },
    )
    .await;
    assert!(popup_ids(&phase).is_empty());
    let map = RougeChoiceEventReply::decode(reply(&phase, CmdId::RougeChoiceEventCmd))
        .unwrap()
        .map
        .unwrap();
    let node = map
        .layer_info
        .unwrap()
        .node_info
        .into_iter()
        .find(|node| node.node_id == Some(node_id))
        .unwrap();
    assert_eq!((node.event_id, node.path_way), (Some(1061511), Some(true)));

    let packets = send(
        &mut ctx,
        &mut receiver,
        CmdId::RougeChoiceEventCmd,
        RougeChoiceEventRequest {
            season: Some(1),
            layer: Some(layer),
            node_id: Some(node_id),
            event_id: Some(1061511),
            choice_id: Some(10615111),
        },
    )
    .await;
    assert_eq!(popup_ids(&packets), vec![vec![8180501]]);
    let popup_pos = packets
        .iter()
        .position(|packet| {
            matches!(
                packet,
                CommandPacket::Push {
                    cmd_id: CmdId::RougeInMapItemUpdatePushCmd,
                    ..
                }
            )
        })
        .unwrap();
    let reply_pos = packets
        .iter()
        .position(|packet| {
            matches!(
                packet,
                CommandPacket::Reply {
                    cmd_id: CmdId::RougeChoiceEventCmd,
                    ..
                }
            )
        })
        .unwrap();
    assert!(
        popup_pos < reply_pos,
        "the client must queue the item view before the choice reply"
    );
    let map = RougeChoiceEventReply::decode(reply(&packets, CmdId::RougeChoiceEventCmd))
        .unwrap()
        .map
        .unwrap();
    let info = map.layer_info.unwrap();
    let current = info
        .node_info
        .iter()
        .find(|node| node.node_id == Some(node_id))
        .unwrap();
    let data: serde_json::Value =
        serde_json::from_str(current.event_data.as_deref().unwrap()).unwrap();
    assert_eq!(current.path_way, Some(true));
    assert_eq!(data["state"], 2);
    let next_id = current.next_node_list[0];
    let next = info
        .node_info
        .iter()
        .find(|node| node.node_id == Some(next_id))
        .unwrap();
    assert_eq!(next.path_way, Some(false));
    assert!(next.last_node_list.contains(&node_id));

    // The actual move reply must expose an unopened fight, not just allow
    // the server-side move. The preceding info push must not pre-empt it.
    let run = database::db::game::rouge::get_run(&db, 93007, 1)
        .await
        .unwrap()
        .unwrap();
    let mut graph: LayerMap = serde_json::from_str(&run.graph).unwrap();
    let next = graph
        .nodes
        .iter_mut()
        .find(|node| node.node_id == next_id)
        .unwrap();
    next.event_id = 101101;
    next.node_type = 1;
    sqlx::query("UPDATE user_rouge_run SET graph = ? WHERE user_id = 93007 AND season = 1")
        .bind(serde_json::to_string(&graph).unwrap())
        .execute(&db)
        .await
        .unwrap();
    let moved = send(
        &mut ctx,
        &mut receiver,
        CmdId::RougeRoundMoveCmd,
        RougeRoundMoveRequest {
            season: Some(1),
            layer: Some(layer),
            node_id: Some(next_id),
        },
    )
    .await;
    let info = RougeRoundMoveReply::decode(reply(&moved, CmdId::RougeRoundMoveCmd))
        .unwrap()
        .map
        .unwrap()
        .layer_info
        .unwrap();
    assert_eq!(info.cur_node, Some(next_id));
    assert!(
        info.node_info
            .iter()
            .find(|node| node.node_id == Some(node_id))
            .unwrap()
            .path_way
            .unwrap()
    );
    let node = info
        .node_info
        .iter()
        .find(|node| node.node_id == Some(next_id))
        .unwrap();
    assert!(node.path_way.unwrap());
    let data: serde_json::Value =
        serde_json::from_str(node.event_data.as_deref().unwrap()).unwrap();
    assert_eq!(
        (node.event_id, data["state"].as_i64()),
        (Some(101101), Some(0))
    );
    assert_map_is_owned_by_reply(&moved, CmdId::RougeRoundMoveCmd);
}

#[tokio::test]
async fn move_reply_is_the_first_map_update_for_each_node_kind() {
    for event in [101101, 105011, 106106, 107029] {
        let (db, mut ctx, mut receiver, layer, current_id) = fixture(106106).await;
        let run = database::db::game::rouge::get_run(&db, 93007, 1)
            .await
            .unwrap()
            .unwrap();
        let mut graph: LayerMap = serde_json::from_str(&run.graph).unwrap();
        let next_id = graph.node(current_id).unwrap().next[0];
        let target = graph
            .nodes
            .iter_mut()
            .find(|node| node.node_id == next_id)
            .unwrap();
        target.event_id = event;
        target.node_type = configs::get().rouge_event(event).unwrap().r#type;
        sqlx::query("UPDATE user_rouge_run SET graph = ?, finished = ? WHERE user_id = 93007 AND season = 1")
            .bind(serde_json::to_string(&graph).unwrap())
            .bind(serde_json::to_string(&vec![current_id]).unwrap())
            .execute(&db).await.unwrap();
        let packets = send(
            &mut ctx,
            &mut receiver,
            CmdId::RougeRoundMoveCmd,
            RougeRoundMoveRequest {
                season: Some(1),
                layer: Some(layer),
                node_id: Some(next_id),
            },
        )
        .await;
        assert_map_is_owned_by_reply(&packets, CmdId::RougeRoundMoveCmd);
        let layer_info = RougeRoundMoveReply::decode(reply(&packets, CmdId::RougeRoundMoveCmd))
            .unwrap()
            .map
            .unwrap()
            .layer_info
            .unwrap();
        assert_eq!(layer_info.cur_node, Some(next_id));
        let node = layer_info
            .node_info
            .iter()
            .find(|node| node.node_id == Some(next_id))
            .unwrap();
        assert_eq!(node.path_way, Some(true));
        let data: serde_json::Value =
            serde_json::from_str(node.event_data.as_deref().unwrap()).unwrap();
        assert_eq!(
            data["state"],
            if event == 101101 { 0 } else { 1 },
            "event {event}"
        );
    }
}

#[tokio::test]
async fn each_route_area_uses_the_same_single_move_transition() {
    let (db, mut ctx, mut receiver, _, current_id) = fixture(106106).await;
    let run = database::db::game::rouge::get_run(&db, 93007, 1)
        .await
        .unwrap()
        .unwrap();
    let original: LayerMap = serde_json::from_str(&run.graph).unwrap();
    let next_id = original.node(current_id).unwrap().next[0];
    for layer in [111, 121, 122, 131, 132, 141, 142, 151, 152, 153, 154] {
        for event in [101403, 105011, 106129, 107012, 108027] {
            let mut graph = original.clone();
            graph.layer_id = layer;
            let target = graph
                .nodes
                .iter_mut()
                .find(|node| node.node_id == next_id)
                .unwrap();
            target.event_id = event;
            target.node_type = configs::get().rouge_event(event).unwrap().r#type;
            sqlx::query("UPDATE user_rouge_run SET layer_id = ?, map_type = 1, stage = 1, node_id = ?, graph = ?, finished = ?, choices = '{}', battle_interactive = '', interactive_index = -1, details = '{}', shop = '{}' WHERE user_id = 93007 AND season = 1")
                .bind(layer).bind(current_id).bind(serde_json::to_string(&graph).unwrap())
                .bind(serde_json::to_string(&vec![current_id]).unwrap()).execute(&db).await.unwrap();
            let packets = send(
                &mut ctx,
                &mut receiver,
                CmdId::RougeRoundMoveCmd,
                RougeRoundMoveRequest {
                    season: Some(1),
                    layer: Some(layer),
                    node_id: Some(next_id),
                },
            )
            .await;
            assert_map_is_owned_by_reply(&packets, CmdId::RougeRoundMoveCmd);
            let info = RougeRoundMoveReply::decode(reply(&packets, CmdId::RougeRoundMoveCmd))
                .unwrap()
                .map
                .unwrap()
                .layer_info
                .unwrap();
            assert_eq!((info.layer_id, info.cur_node), (Some(layer), Some(next_id)));
            let node = info
                .node_info
                .iter()
                .find(|node| node.node_id == Some(next_id))
                .unwrap();
            let data: serde_json::Value =
                serde_json::from_str(node.event_data.as_deref().unwrap()).unwrap();
            assert_eq!(
                data["state"],
                if event == 101403 { 0 } else { 1 },
                "layer {layer}, event {event}"
            );
        }
    }
}

#[tokio::test]
async fn leaving_safe_zones_supplies_both_map_snapshots_for_all_later_areas() {
    for (layer, next_layer) in [
        (111, 121),
        (111, 122),
        (121, 131),
        (121, 132),
        (131, 141),
        (131, 142),
    ] {
        let (db, mut ctx, mut receiver, _, _) = fixture(106106).await;
        sqlx::query("UPDATE user_rouge_run SET layer_id = ?, map_type = 2, middle_layer_id = ?, position_index = -1, battle_interactive = '', interactive_index = -1 WHERE user_id = 93007 AND season = 1")
            .bind(layer).bind(layer).execute(&db).await.unwrap();
        let packets = send(
            &mut ctx,
            &mut receiver,
            CmdId::RougeLeaveMiddleLayerCmd,
            RougeLeaveMiddleLayerRequest {
                season: Some(1),
                layer: Some(layer),
                middle_layer: Some(layer),
                next_layer: Some(next_layer),
            },
        )
        .await;
        let response =
            RougeLeaveMiddleLayerReply::decode(reply(&packets, CmdId::RougeLeaveMiddleLayerCmd))
                .unwrap();
        let created = response
            .create_event_map
            .expect("the client creates the new map from this snapshot");
        assert_eq!(
            response.final_map.as_ref(),
            Some(&created),
            "the map-creation flow needs its final snapshot"
        );
        let info = created.layer_info.unwrap();
        assert_eq!(info.layer_id, Some(next_layer));
        let start = info
            .node_info
            .iter()
            .find(|n| n.node_id == info.cur_node)
            .unwrap();
        let target = start.next_node_list[0];
        let packets = send(
            &mut ctx,
            &mut receiver,
            CmdId::RougeRoundMoveCmd,
            RougeRoundMoveRequest {
                season: Some(1),
                layer: Some(next_layer),
                node_id: Some(target),
            },
        )
        .await;
        assert_map_is_owned_by_reply(&packets, CmdId::RougeRoundMoveCmd);
        let info = RougeRoundMoveReply::decode(reply(&packets, CmdId::RougeRoundMoveCmd))
            .unwrap()
            .map
            .unwrap()
            .layer_info
            .unwrap();
        assert_eq!(info.cur_node, Some(target));
        assert!(
            info.node_info
                .iter()
                .any(|node| node.node_id == Some(target) && node.path_way == Some(true))
        );
    }
}

#[tokio::test]
async fn old_town_fight_drop_allows_the_next_step_with_or_without_recruitment() {
    for initial_exp in [0, 8] {
        let (db, mut ctx, mut receiver, _, _) = fixture(101403).await;
        let node = |stage, id, event_id, node_type, last: &[i32], next: &[i32]| MapNode {
            stage,
            node_id: id,
            event_id,
            node_type,
            last: last.to_vec(),
            next: next.to_vec(),
        };
        let graph = LayerMap {
            layer_id: 142,
            stages: 6,
            nodes: vec![
                node(0, 1, 0, 0, &[], &[11]),
                node(1, 11, 102405, 2, &[1], &[22]),
                node(2, 22, 106129, 6, &[11], &[31]),
                node(3, 31, 101403, 1, &[22], &[41]),
                node(4, 41, 107012, 7, &[31], &[51]),
                node(5, 51, 103405, 3, &[41], &[]),
            ],
        };
        let bag = RunBag::from_layout("8#8", "").unwrap();
        sqlx::query("UPDATE user_rouge_run SET layer_id = 142, map_type = 1, stage = 3, node_id = 31, graph = ?, finished = '[11,22,31]', choices = '{}', bag = ?, details = '{}', team_exp = ?, battle_interactive = '12#1004', interactive_index = 0 WHERE user_id = 93007 AND season = 1")
            .bind(serde_json::to_string(&graph).unwrap()).bind(serde_json::to_string(&bag).unwrap())
            .bind(initial_exp).execute(&db).await.unwrap();
        let packets = send(
            &mut ctx,
            &mut receiver,
            CmdId::RougeRougeSelectDropCmd,
            RougeSelectDropRequest {
                season: Some(1),
                collection_pos: vec![0],
            },
        )
        .await;
        assert_map_is_owned_by_reply(&packets, CmdId::RougeRougeSelectDropCmd);
        let map = RougeSelectDropReply::decode(reply(&packets, CmdId::RougeRougeSelectDropCmd))
            .unwrap()
            .map
            .unwrap();
        if initial_exp == 8 {
            assert_eq!(map.cur_interactive.as_deref(), Some("5"));
            // An empty choice is allowed by the original client's recruit UI.
            let packets = send(
                &mut ctx,
                &mut receiver,
                CmdId::RougeRecruitHeroCmd,
                RougeRecruitHeroRequest {
                    season: Some(1),
                    hero_ids: vec![],
                },
            )
            .await;
            let map_pushes: Vec<_> = packets
                .iter()
                .filter_map(|packet| match packet {
                    CommandPacket::Push {
                        cmd_id: CmdId::RougeLayerMapInfoPushCmd,
                        body,
                        ..
                    } => Some(
                        sonettobuf::RougeLayerMapInfoPush::decode(body.as_slice())
                            .unwrap()
                            .map
                            .unwrap(),
                    ),
                    _ => None,
                })
                .collect();
            assert_eq!(map_pushes.len(), 1);
            assert!(map_pushes[0].cur_interactive.is_none());
        } else {
            assert!(map.cur_interactive.is_none());
        }
        let info = RougeManager::new(93007)
            .original_info(&db, 1)
            .await
            .unwrap()
            .rouge_info
            .unwrap()
            .map_info
            .unwrap()
            .layer_info
            .unwrap();
        let current = info
            .node_info
            .iter()
            .find(|node| node.node_id == Some(31))
            .unwrap();
        let state: serde_json::Value =
            serde_json::from_str(current.event_data.as_deref().unwrap()).unwrap();
        assert_eq!(state["state"], 2);
        assert_eq!(current.path_way, Some(true));
        let successor = info
            .node_info
            .iter()
            .find(|node| node.node_id == Some(41))
            .unwrap();
        assert!(successor.last_node_list.contains(&31));
        let packets = send(
            &mut ctx,
            &mut receiver,
            CmdId::RougeRoundMoveCmd,
            RougeRoundMoveRequest {
                season: Some(1),
                layer: Some(142),
                node_id: Some(41),
            },
        )
        .await;
        assert_map_is_owned_by_reply(&packets, CmdId::RougeRoundMoveCmd);
        let info = RougeRoundMoveReply::decode(reply(&packets, CmdId::RougeRoundMoveCmd))
            .unwrap()
            .map
            .unwrap()
            .layer_info
            .unwrap();
        assert_eq!((info.layer_id, info.cur_node), (Some(142), Some(41)));
        let event = info
            .node_info
            .iter()
            .find(|node| node.node_id == Some(41))
            .unwrap();
        let state: serde_json::Value =
            serde_json::from_str(event.event_data.as_deref().unwrap()).unwrap();
        assert_eq!(state["state"], 1);
    }
}

#[test]
fn reported_old_town_fight_settles_selects_a_drop_and_moves_on() {
    std::thread::Builder::new().stack_size(32 * 1024 * 1024).spawn(|| {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
            let (db, mut ctx, mut receiver, _, _) = fixture(101403).await;
            let node = |stage, id, event_id, node_type, last: &[i32], next: &[i32]| MapNode {
                stage, node_id: id, event_id, node_type, last: last.to_vec(), next: next.to_vec(),
            };
            let graph = LayerMap { layer_id: 142, stages: 5, nodes: vec![
                node(0, 1, 0, 0, &[], &[11]),
                node(1, 11, 102405, 2, &[1], &[22]),
                node(2, 22, 106129, 6, &[11], &[31]),
                node(3, 31, 101403, 1, &[22], &[41]),
                node(4, 41, 107012, 7, &[31], &[]),
            ]};
            let bag = RunBag::from_layout("8#8", "").unwrap();
            sqlx::query("UPDATE user_rouge_run SET layer_id = 142, map_type = 1, stage = 3, node_id = 31, graph = ?, finished = '[11,22]', choices = '{}', bag = ?, details = '{}', team_exp = 0, battle_interactive = '', interactive_index = -1 WHERE user_id = 93007 AND season = 1")
                .bind(serde_json::to_string(&graph).unwrap()).bind(serde_json::to_string(&bag).unwrap())
                .execute(&db).await.unwrap();
            let episode = configs::get().rouge_fight_episode(101403).unwrap();
            assert_eq!(episode, 2901133);
            let battle_id = configs::get().episode.get(episode).unwrap().battle_id;
            let fight_id = database::db::game::battle::create_fight_instance(&db,
                database::db::game::battle::NewFightInstance { user_id: 93007, episode_id: episode,
                    battle_id, multiplication: 1, entry_cost: "{}", checkpoint: "{}", created_at: 0 }).await.unwrap();
            let entity = |uid, model_id, hp| sonettobuf::FightEntityInfo {
                uid: Some(uid), model_id: Some(model_id), current_hp: Some(hp),
                attr: Some(sonettobuf::HeroAttribute { hp: Some(100), ..Default::default() }),
                ..Default::default()
            };
            let fight = sonettobuf::Fight {
                battle_id: Some(battle_id),
                attacker: Some(sonettobuf::FightTeam { entitys: vec![entity(1, 3003, 40)], ..Default::default() }),
                defender: Some(sonettobuf::FightTeam { entitys: vec![entity(-1, 2001, 0)], ..Default::default() }),
                ..Default::default()
            };
            ctx.player_mut().unwrap().battle.restore_active(crate::player::battle::ActiveBattle {
                chapter_id: 2901, episode_id: episode, battle_id, fight_id: Some(fight_id),
                fight_group: Some(FightGroup { hero_list: vec![1], ..Default::default() }),
                runtime: battle::tooling::unstarted_battle(battle::catalog::BattleCatalog::new(configs::get()), fight).unwrap(),
                ..Default::default()
            });
            let packets = send(&mut ctx, &mut receiver, CmdId::FightEndFightCmd,
                sonettobuf::EndFightRequest { is_abort: Some(false) }).await;
            let maps: Vec<_> = packets.iter().filter_map(|packet| match packet {
                CommandPacket::Push { cmd_id: CmdId::RougeLayerMapInfoPushCmd, body, .. } =>
                    Some(sonettobuf::RougeLayerMapInfoPush::decode(body.as_slice()).unwrap().map.unwrap()),
                CommandPacket::Push { cmd_id: CmdId::RougeInfoPushCmd, body, .. } => {
                    assert!(sonettobuf::RougeInfoPush::decode(body.as_slice()).unwrap().rouge_info.unwrap().map_info.is_none());
                    None
                }
                _ => None,
            }).collect();
            assert_eq!(maps.len(), 1);
            assert_eq!(maps[0].cur_interactive.as_deref(), Some("12#1004"));
            let packets = send(&mut ctx, &mut receiver, CmdId::RougeRougeSelectDropCmd,
                RougeSelectDropRequest { season: Some(1), collection_pos: vec![0] }).await;
            assert_map_is_owned_by_reply(&packets, CmdId::RougeRougeSelectDropCmd);
            let result = RougeSelectDropReply::decode(reply(&packets, CmdId::RougeRougeSelectDropCmd)).unwrap().map.unwrap();
            assert!(result.cur_interactive.is_none());
            let packets = send(&mut ctx, &mut receiver, CmdId::RougeRoundMoveCmd,
                RougeRoundMoveRequest { season: Some(1), layer: Some(142), node_id: Some(41) }).await;
            assert_map_is_owned_by_reply(&packets, CmdId::RougeRoundMoveCmd);
            let info = RougeRoundMoveReply::decode(reply(&packets, CmdId::RougeRoundMoveCmd)).unwrap().map.unwrap().layer_info.unwrap();
            assert_eq!(info.cur_node, Some(41));
        });
    }).unwrap().join().unwrap();
}

#[tokio::test]
async fn shop_allows_multiple_purchases_then_unlocks_the_next_node() {
    let event = 107029;
    let (db, mut ctx, mut receiver, layer, node_id) = fixture(event).await;
    sqlx::query("UPDATE user_rouge_run SET coin = 100000 WHERE user_id = 93007 AND season = 1")
        .execute(&db)
        .await
        .unwrap();
    for position in [1, 2] {
        let packets = send(
            &mut ctx,
            &mut receiver,
            CmdId::RougeBuyGoodsCmd,
            RougeBuyGoodsRequest {
                season: Some(1),
                layer: Some(layer),
                node_id: Some(node_id),
                event_id: Some(event),
                goods_pos: vec![position],
            },
        )
        .await;
        assert_map_is_owned_by_reply(&packets, CmdId::RougeBuyGoodsCmd);
        let map = RougeBuyGoodsReply::decode(reply(&packets, CmdId::RougeBuyGoodsCmd))
            .unwrap()
            .map
            .unwrap();
        let node = map
            .layer_info
            .unwrap()
            .node_info
            .into_iter()
            .find(|n| n.node_id == Some(node_id))
            .unwrap();
        let data: serde_json::Value =
            serde_json::from_str(node.event_data.as_deref().unwrap()).unwrap();
        assert_eq!(data["state"], 1, "buying must not close the shop");
        assert!(
            data["boughtGoodsPosSet"]
                .as_array()
                .unwrap()
                .iter()
                .any(|p| p.as_i64() == Some(position as i64))
        );
    }
    let packets = send(
        &mut ctx,
        &mut receiver,
        CmdId::RougeEndShopEventCmd,
        RougeEndShopEventRequest {
            season: Some(1),
            layer: Some(layer),
            node_id: Some(node_id),
            event_id: Some(event),
        },
    )
    .await;
    assert_map_is_owned_by_reply(&packets, CmdId::RougeEndShopEventCmd);
    let map = RougeEndShopEventReply::decode(reply(&packets, CmdId::RougeEndShopEventCmd))
        .unwrap()
        .map
        .unwrap();
    let info = map.layer_info.unwrap();
    let node = info
        .node_info
        .iter()
        .find(|n| n.node_id == Some(node_id))
        .unwrap();
    assert_eq!(node.path_way, Some(true));
    let data: serde_json::Value =
        serde_json::from_str(node.event_data.as_deref().unwrap()).unwrap();
    assert_eq!(data["state"], 2);
    let next = node.next_node_list[0];
    let next_node = info
        .node_info
        .iter()
        .find(|n| n.node_id == Some(next))
        .unwrap();
    assert!(next_node.last_node_list.contains(&node_id));
    assert_eq!(next_node.path_way, Some(false));
    // A player who was already stuck may reconnect to the finished shop.
    // Its persisted state must still expose the same outgoing route.
    let resumed = RougeManager::new(93007)
        .original_info(&db, 1)
        .await
        .unwrap()
        .rouge_info
        .unwrap()
        .map_info
        .unwrap()
        .layer_info
        .unwrap();
    let resumed_node = resumed
        .node_info
        .iter()
        .find(|n| n.node_id == Some(node_id))
        .unwrap();
    let resumed_data: serde_json::Value =
        serde_json::from_str(resumed_node.event_data.as_deref().unwrap()).unwrap();
    assert_eq!(resumed_data["state"], 2);
    assert_eq!(resumed_node.path_way, Some(true));
    assert!(resumed_node.next_node_list.contains(&next));
    let moved = send(
        &mut ctx,
        &mut receiver,
        CmdId::RougeRoundMoveCmd,
        RougeRoundMoveRequest {
            season: Some(1),
            layer: Some(layer),
            node_id: Some(next),
        },
    )
    .await;
    assert_map_is_owned_by_reply(&moved, CmdId::RougeRoundMoveCmd);
}

#[tokio::test]
async fn closing_a_last_node_shop_enters_the_safe_zone_once() {
    let event = 107029;
    let (db, mut ctx, mut receiver, layer, node_id) = fixture(event).await;
    let run = database::db::game::rouge::get_run(&db, 93007, 1)
        .await
        .unwrap()
        .unwrap();
    let mut graph: LayerMap = serde_json::from_str(&run.graph).unwrap();
    graph
        .nodes
        .iter_mut()
        .find(|node| node.node_id == node_id)
        .unwrap()
        .next
        .clear();
    sqlx::query("UPDATE user_rouge_run SET graph = ? WHERE user_id = 93007 AND season = 1")
        .bind(serde_json::to_string(&graph).unwrap())
        .execute(&db)
        .await
        .unwrap();
    let packets = send(
        &mut ctx,
        &mut receiver,
        CmdId::RougeEndShopEventCmd,
        RougeEndShopEventRequest {
            season: Some(1),
            layer: Some(layer),
            node_id: Some(node_id),
            event_id: Some(event),
        },
    )
    .await;
    assert_map_is_owned_by_reply(&packets, CmdId::RougeEndShopEventCmd);
    let map = RougeEndShopEventReply::decode(reply(&packets, CmdId::RougeEndShopEventCmd))
        .unwrap()
        .map
        .unwrap();
    assert_eq!(map.map_type, Some(2));
    assert!(map.middle_layer_info.is_some());
    let saved = database::db::game::rouge::get_run(&db, 93007, 1)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(saved.map_type, 2);
    let resumed = RougeManager::new(93007)
        .original_info(&db, 1)
        .await
        .unwrap()
        .rouge_info
        .unwrap()
        .map_info
        .unwrap();
    assert_eq!(resumed.map_type, Some(2));
}

#[tokio::test]
async fn surrender_then_automatic_reward_sends_one_real_item_display() {
    let (db, mut ctx, mut receiver, layer, node_id) = fixture(106103).await;
    let before = database::db::game::rouge::get_run(&db, 93007, 1)
        .await
        .unwrap()
        .unwrap();
    let bag: RunBag = serde_json::from_str(&before.bag).unwrap();
    let lost = bag.items.first().unwrap().uid;
    let choice = send(
        &mut ctx,
        &mut receiver,
        CmdId::RougeChoiceEventCmd,
        RougeChoiceEventRequest {
            season: Some(1),
            layer: Some(layer),
            node_id: Some(node_id),
            event_id: Some(106103),
            choice_id: Some(10610302),
        },
    )
    .await;
    assert!(popup_ids(&choice).is_empty());
    let packets = send(
        &mut ctx,
        &mut receiver,
        CmdId::RougeSelectLostCollectionCmd,
        RougeSelectLostCollectionRequest {
            season: Some(1),
            collection_uid: vec![lost],
        },
    )
    .await;
    let after = database::db::game::rouge::get_run(&db, 93007, 1)
        .await
        .unwrap()
        .unwrap();
    let after_bag: RunBag = serde_json::from_str(&after.bag).unwrap();
    let new_id = after_bag
        .items
        .iter()
        .find(|item| !bag.items.iter().any(|old| old.uid == item.uid))
        .unwrap()
        .item_id;
    assert_eq!(popup_ids(&packets), vec![vec![new_id]]);
    let map = RougeSelectLostCollectionReply::decode(reply(
        &packets,
        CmdId::RougeSelectLostCollectionCmd,
    ))
    .unwrap()
    .map
    .unwrap();
    let node = map
        .layer_info
        .unwrap()
        .node_info
        .into_iter()
        .find(|node| node.node_id == Some(node_id))
        .unwrap();
    assert_eq!(node.path_way, Some(true));
    let data: serde_json::Value =
        serde_json::from_str(node.event_data.as_deref().unwrap()).unwrap();
    assert_eq!(data["state"], 2);
}

#[tokio::test]
async fn selected_drop_is_not_shown_a_second_time_as_an_automatic_reward() {
    let (db, mut ctx, mut receiver, layer, node_id) = fixture(106105).await;
    sqlx::query("UPDATE user_rouge_run SET coin = 500 WHERE user_id = 93007 AND season = 1")
        .execute(&db)
        .await
        .unwrap();
    let choice = send(
        &mut ctx,
        &mut receiver,
        CmdId::RougeChoiceEventCmd,
        RougeChoiceEventRequest {
            season: Some(1),
            layer: Some(layer),
            node_id: Some(node_id),
            event_id: Some(106105),
            choice_id: Some(10610502),
        },
    )
    .await;
    let map = RougeChoiceEventReply::decode(reply(&choice, CmdId::RougeChoiceEventCmd))
        .unwrap()
        .map
        .unwrap();
    assert_eq!(map.cur_interactive.as_deref(), Some("1#10610502"));
    let packets = send(
        &mut ctx,
        &mut receiver,
        CmdId::RougeRougeSelectDropCmd,
        RougeSelectDropRequest {
            season: Some(1),
            collection_pos: vec![0],
        },
    )
    .await;
    let result =
        RougeSelectDropReply::decode(reply(&packets, CmdId::RougeRougeSelectDropCmd)).unwrap();
    assert_eq!(result.collection_id.len(), 1);
    assert!(
        !popup_ids(&packets)
            .iter()
            .flatten()
            .any(|id| *id == result.collection_id[0]),
        "an item already shown in the selection view must not be shown again as an automatic drop"
    );
}

#[tokio::test]
async fn selected_items_are_sent_to_the_bag_or_warehouse_according_to_space() {
    for full in [false, true] {
        let (db, mut ctx, mut receiver, layer, node_id) = fixture(106105).await;
        let mut bag = if full {
            RunBag::from_layout("1#1", "8140101#0#0#0").unwrap()
        } else {
            RunBag::from_layout("8#8", "").unwrap()
        };
        let old_candidate = bag.add(8140201).unwrap();
        sqlx::query(
            "UPDATE user_rouge_run SET coin = 500, bag = ? WHERE user_id = 93007 AND season = 1",
        )
        .bind(serde_json::to_string(&bag).unwrap())
        .execute(&db)
        .await
        .unwrap();
        send(
            &mut ctx,
            &mut receiver,
            CmdId::RougeChoiceEventCmd,
            RougeChoiceEventRequest {
                season: Some(1),
                layer: Some(layer),
                node_id: Some(node_id),
                event_id: Some(106105),
                choice_id: Some(10610502),
            },
        )
        .await;
        let packets = send(
            &mut ctx,
            &mut receiver,
            CmdId::RougeRougeSelectDropCmd,
            RougeSelectDropRequest {
                season: Some(1),
                collection_pos: vec![0],
            },
        )
        .await;
        let chosen = RougeSelectDropReply::decode(reply(&packets, CmdId::RougeRougeSelectDropCmd))
            .unwrap()
            .collection_id[0];
        let run = database::db::game::rouge::get_run(&db, 93007, 1)
            .await
            .unwrap()
            .unwrap();
        let saved: RunBag = serde_json::from_str(&run.bag).unwrap();
        let item = saved
            .items
            .iter()
            .find(|item| item.item_id == chosen && bag.item(item.uid).is_none())
            .unwrap();
        assert_eq!(RunBag::is_placed(item), !full);
        assert!(!RunBag::is_placed(saved.item(old_candidate.uid).unwrap()));
        let expected_cmd = if full {
            CmdId::RougeAddItemWarehousePushCmd
        } else {
            CmdId::RougeAddItemBagPushCmd
        };
        let body = packets
            .iter()
            .find_map(|packet| match packet {
                CommandPacket::Push { cmd_id, body, .. } if *cmd_id == expected_cmd => Some(body),
                _ => None,
            })
            .expect("the client must receive the location of the acquired item");
        let reported_uid = if full {
            sonettobuf::RougeAddItemWarehousePush::decode(body.as_slice())
                .unwrap()
                .items[0]
                .id
        } else {
            sonettobuf::RougeAddItemBagPush::decode(body.as_slice())
                .unwrap()
                .layouts[0]
                .item
                .as_ref()
                .unwrap()
                .id
        };
        assert_eq!(reported_uid, Some(item.uid));
    }
}

#[test]
fn captured_bedrock_encounter_starts_and_reconnects() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(async {
                    crate::net::app::init_test_server_config();
                    let (db, mut ctx, mut receiver, _, _) = fixture(102304).await;
                    let episode = configs::get().rouge_fight_episode(102304).unwrap();
                    assert_eq!(episode, 2902211);
                    let packets = send(
                        &mut ctx,
                        &mut receiver,
                        CmdId::StartDungeonCmd,
                        StartDungeonRequest {
                            chapter_id: Some(2901),
                            episode_id: Some(episode),
                            fight_group: Some(FightGroup {
                                hero_list: vec![1],
                                ..Default::default()
                            }),
                            ..Default::default()
                        },
                    )
                    .await;
                    assert!(
                        StartDungeonReply::decode(reply(&packets, CmdId::StartDungeonCmd))
                            .unwrap()
                            .fight
                            .is_some()
                    );
                    let saved = database::db::game::battle::load_active_fight(&db, 93007)
                        .await
                        .unwrap()
                        .unwrap();
                    ctx.player = Some(Player::new(93007, PlayerState::new(93007, 0)));
                    let packets = send(
                        &mut ctx,
                        &mut receiver,
                        CmdId::ReconnectFightCmd,
                        ReconnectFightRequest {},
                    )
                    .await;
                    assert!(
                        ReconnectFightReply::decode(reply(&packets, CmdId::ReconnectFightCmd))
                            .unwrap()
                            .fight
                            .is_some()
                    );
                    assert_eq!(
                        database::db::game::battle::load_active_fight(&db, 93007)
                            .await
                            .unwrap()
                            .unwrap()
                            .id,
                        saved.id
                    );
                });
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn rouge_result_populates_episode_before_the_fight_end_without_normal_rewards() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(async {
                    for won in [true, false] {
                        let (db, mut ctx, mut receiver, _, _) = fixture(101101).await;
                        let episode = configs::get().rouge_fight_episode(101101).unwrap();
                        let battle_id = configs::get().episode.get(episode).unwrap().battle_id;
                        let fight_id = database::db::game::battle::create_fight_instance(
                            &db,
                            database::db::game::battle::NewFightInstance {
                                user_id: 93007,
                                episode_id: episode,
                                battle_id,
                                multiplication: 1,
                                entry_cost: "{}",
                                checkpoint: "{}",
                                created_at: 0,
                            },
                        )
                        .await
                        .unwrap();
                        let entity = |uid, model_id, hp| sonettobuf::FightEntityInfo {
                            uid: Some(uid),
                            model_id: Some(model_id),
                            current_hp: Some(hp),
                            attr: Some(sonettobuf::HeroAttribute {
                                hp: Some(100),
                                ..Default::default()
                            }),
                            ..Default::default()
                        };
                        let fight = sonettobuf::Fight {
                            battle_id: Some(battle_id),
                            attacker: Some(sonettobuf::FightTeam {
                                entitys: vec![entity(1, 3003, if won { 40 } else { 0 })],
                                ..Default::default()
                            }),
                            defender: Some(sonettobuf::FightTeam {
                                entitys: vec![entity(-1, 2001, if won { 0 } else { 100 })],
                                ..Default::default()
                            }),
                            ..Default::default()
                        };
                        let active = crate::player::battle::ActiveBattle {
                            chapter_id: 2901,
                            episode_id: episode,
                            battle_id,
                            fight_id: Some(fight_id),
                            fight_group: Some(FightGroup {
                                hero_list: vec![1],
                                ..Default::default()
                            }),
                            runtime: battle::tooling::unstarted_battle(
                                battle::catalog::BattleCatalog::new(configs::get()),
                                fight,
                            )
                            .unwrap(),
                            ..Default::default()
                        };
                        ctx.player_mut().unwrap().battle.restore_active(active);
                        let packets = send(
                            &mut ctx,
                            &mut receiver,
                            CmdId::FightEndFightCmd,
                            sonettobuf::EndFightRequest {
                                is_abort: Some(false),
                            },
                        )
                        .await;
                        let position = |wanted| {
                            packets
                                .iter()
                                .position(|packet| {
                                    matches!(packet,
                    CommandPacket::Push { cmd_id, .. } if *cmd_id == wanted)
                                })
                                .unwrap()
                        };
                        let metadata_pos = position(CmdId::DungeonEndDungeonPushCmd);
                        assert!(position(CmdId::RougeFightResultPushCmd) < metadata_pos);
                        assert!(metadata_pos < position(CmdId::FightEndFightPushCmd));
                        let metadata = match &packets[metadata_pos] {
                            CommandPacket::Push { body, .. } => {
                                sonettobuf::EndDungeonPush::decode(body.as_slice()).unwrap()
                            }
                            _ => unreachable!(),
                        };
                        assert_eq!(
                            (metadata.chapter_id, metadata.episode_id),
                            (Some(2901), Some(episode))
                        );
                        assert_eq!(metadata.star, Some(if won { 2 } else { 0 }));
                        assert_eq!(metadata.player_exp, Some(0));
                        assert!(
                            metadata.first_bonus.is_empty()
                                && metadata.normal_bonus.is_empty()
                                && metadata.drop_bonus.is_empty()
                        );
                        let count: i64 = sqlx::query_scalar(
                            "SELECT COUNT(*) FROM user_dungeons WHERE user_id = 93007",
                        )
                        .fetch_one(&db)
                        .await
                        .unwrap();
                        assert_eq!(count, 0);
                    }
                });
        })
        .unwrap()
        .join()
        .unwrap();
}

#[tokio::test]
async fn rest_choices_fit_client_layout_and_a_selection_advances() {
    for (event, sleep, revive, essence, disk, item, count) in [
        (108001, 10810101, 10810102, 10810103, 10810104, 10810105, 4),
        (106102, 10610201, 10610202, 10610203, 10610204, 10610205, 3),
    ] {
        let (db, mut ctx, mut receiver, layer, node_id) = fixture(event).await;
        let info = RougeManager::new(93007)
            .original_info(&db, 1)
            .await
            .unwrap()
            .rouge_info
            .unwrap();
        let layer_info = info.map_info.unwrap().layer_info.unwrap();
        let node = layer_info
            .node_info
            .iter()
            .find(|node| node.node_id == Some(node_id))
            .unwrap();
        let data: serde_json::Value =
            serde_json::from_str(node.event_data.as_deref().unwrap()).unwrap();
        let choices: Vec<i32> = data["canChoiceSet"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_i64().unwrap() as i32)
            .collect();
        assert_eq!(choices.len(), count, "event {event}");
        assert!(choices.contains(&sleep) && choices.contains(&essence));
        assert_eq!(choices.contains(&revive), event == 108001);
        assert_ne!(choices.contains(&disk), choices.contains(&item));
        let packets = send(
            &mut ctx,
            &mut receiver,
            CmdId::RougeChoiceEventCmd,
            RougeChoiceEventRequest {
                season: Some(1),
                layer: Some(layer),
                node_id: Some(node_id),
                event_id: Some(event),
                choice_id: Some(sleep),
            },
        )
        .await;
        let map = RougeChoiceEventReply::decode(reply(&packets, CmdId::RougeChoiceEventCmd))
            .unwrap()
            .map
            .unwrap();
        let layer_info = map.layer_info.unwrap();
        let node = layer_info
            .node_info
            .iter()
            .find(|node| node.node_id == Some(node_id))
            .unwrap();
        let data: serde_json::Value =
            serde_json::from_str(node.event_data.as_deref().unwrap()).unwrap();
        assert_eq!(data["state"], 2);
        assert!(data["canChoiceSet"].as_array().unwrap().len() <= 4);
        let next_id = node.next_node_list[0];
        send(
            &mut ctx,
            &mut receiver,
            CmdId::RougeRoundMoveCmd,
            RougeRoundMoveRequest {
                season: Some(1),
                layer: Some(layer),
                node_id: Some(next_id),
            },
        )
        .await;
    }
}

#[test]
fn arriving_at_a_fight_allows_a_real_start_and_reconnect() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(async {
                    crate::net::app::init_test_server_config();
                    let (db, mut ctx, mut receiver, _layer, node_id) = fixture(101101).await;
                    let manager = RougeManager::new(93007);
                    let info = manager
                        .original_info(&db, 1)
                        .await
                        .unwrap()
                        .rouge_info
                        .unwrap();
                    let layer = info.map_info.unwrap().layer_info.unwrap();
                    let node = layer
                        .node_info
                        .iter()
                        .find(|node| node.node_id == Some(node_id))
                        .unwrap();
                    let data: serde_json::Value =
                        serde_json::from_str(node.event_data.as_deref().unwrap()).unwrap();
                    assert_eq!(node.path_way, Some(true));
                    assert_eq!(
                        data["state"], 0,
                        "client must see Init to open the formation screen"
                    );
                    let episode = configs::get().rouge_fight_episode(101101).unwrap();
                    let packets = send(
                        &mut ctx,
                        &mut receiver,
                        CmdId::StartDungeonCmd,
                        StartDungeonRequest {
                            chapter_id: Some(2901),
                            episode_id: Some(episode),
                            fight_group: Some(FightGroup {
                                hero_list: vec![1],
                                ..Default::default()
                            }),
                            ..Default::default()
                        },
                    )
                    .await;
                    assert!(
                        StartDungeonReply::decode(reply(&packets, CmdId::StartDungeonCmd))
                            .unwrap()
                            .fight
                            .is_some()
                    );
                    let saved = database::db::game::battle::load_active_fight(&db, 93007)
                        .await
                        .unwrap()
                        .unwrap();
                    assert_eq!(saved.episode_id, episode);
                    let info = manager
                        .original_info(&db, 1)
                        .await
                        .unwrap()
                        .rouge_info
                        .unwrap();
                    let layer = info.map_info.unwrap().layer_info.unwrap();
                    let node = layer
                        .node_info
                        .iter()
                        .find(|node| node.node_id == Some(node_id))
                        .unwrap();
                    let data: serde_json::Value =
                        serde_json::from_str(node.event_data.as_deref().unwrap()).unwrap();
                    assert_eq!(
                        data["state"], 1,
                        "an actual saved fight should be resumable"
                    );

                    // A new session must restore the original checkpoint, not start a
                    // second battle or discard the saved fight.
                    ctx.player = Some(Player::new(93007, PlayerState::new(93007, 0)));
                    let packets = send(
                        &mut ctx,
                        &mut receiver,
                        CmdId::ReconnectFightCmd,
                        ReconnectFightRequest {},
                    )
                    .await;
                    assert!(
                        ReconnectFightReply::decode(reply(&packets, CmdId::ReconnectFightCmd))
                            .unwrap()
                            .fight
                            .is_some()
                    );
                    assert_eq!(
                        database::db::game::battle::load_active_fight(&db, 93007)
                            .await
                            .unwrap()
                            .unwrap()
                            .id,
                        saved.id
                    );
                });
        })
        .unwrap()
        .join()
        .unwrap();
}

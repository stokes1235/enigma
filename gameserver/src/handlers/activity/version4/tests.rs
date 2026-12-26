use super::*;
use crate::{
    net::{app::AppState, outbound::CommandPacket},
    player::{Player, PlayerState},
};
use database::models::game::heros::{HeroModel, UserHeroModel};
use sqlx::SqlitePool;
use tokio::sync::mpsc;

async fn connection() -> (ConnectionContext, mpsc::Receiver<CommandPacket>) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/excel2json");
    config::init(path.to_str().unwrap()).unwrap();
    let db = SqlitePool::connect("sqlite::memory:").await.unwrap();
    database::run_migrations(&db).await.unwrap();
    sqlx::query("INSERT INTO users (id, username, created_at, updated_at) VALUES (1, 'version4-runtime', 0, 0)")
        .execute(&db).await.unwrap();
    let state = Box::leak(Box::new(AppState::new(db, config::configs::get())));
    let (sender, receiver) = mpsc::channel(256);
    let mut ctx = ConnectionContext::new(sender, state);
    ctx.player = Some(Player::new(1, PlayerState::new(1, 0)));
    (ctx, receiver)
}

fn request(cmd: CmdId, body: impl Message) -> ClientPacket {
    ClientPacket {
        sequence: 0,
        cmd_id: cmd as i16,
        up_tag: 7,
        data: body.encode_to_vec(),
    }
}

fn drain(receiver: &mut mpsc::Receiver<CommandPacket>) -> Vec<CommandPacket> {
    let mut packets = Vec::new();
    while let Ok(packet) = receiver.try_recv() {
        packets.push(packet);
    }
    packets
}

#[tokio::test]
async fn version4_lottery_syncs_rewards_without_interrupting_the_client_wheel() {
    let (mut ctx, mut receiver) = connection().await;
    on_act245_get_info(
        &mut ctx,
        request(
            CmdId::Act245GetInfoCmd,
            Act245GetInfoRequest {
                activity_id: Some(14021),
            },
        ),
    )
    .await
    .unwrap();
    let packets = drain(&mut receiver);
    assert!(!packets.iter().any(|p| matches!(
        p,
        CommandPacket::Push {
            cmd_id: CmdId::MaterialChangePushCmd,
            ..
        }
    )));
    for count in [1, 4] {
        on_act245_summon(
            &mut ctx,
            request(
                CmdId::Act245SummonCmd,
                Act245SummonRequest {
                    activity_id: Some(14021),
                    count: Some(count),
                },
            ),
        )
        .await
        .unwrap();
        let packets = drain(&mut receiver);
        assert!(
            !packets.iter().any(|p| matches!(
                p,
                CommandPacket::Push {
                    cmd_id: CmdId::MaterialChangePushCmd,
                    ..
                }
            )),
            "CandyRoom reveals its own rewards after its animation"
        );
        assert!(packets.iter().any(|p| matches!(
            p,
            CommandPacket::Push {
                cmd_id: CmdId::CurrencyChangePushCmd,
                ..
            }
        )));
        let Some(CommandPacket::Reply {
            cmd_id: CmdId::Act245SummonCmd,
            body,
            up_tag: 7,
            ..
        }) = packets.last()
        else {
            panic!("draw reply must follow committed inventory updates")
        };
        let reply = Act245SummonReply::decode(&**body).unwrap();
        assert_eq!(reply.reward_ids.len(), count as usize);
    }
    let tickets: i32 = sqlx::query_scalar(
        "SELECT quantity FROM currencies WHERE user_id = 1 AND currency_id = 4002",
    )
    .fetch_one(ctx.state.db)
    .await
    .unwrap();
    assert_eq!(tickets, 0);
}

#[tokio::test]
async fn version4_reverie_item_sends_upgraded_hero_before_consumed_item_update() {
    let (mut ctx, mut receiver) = connection().await;
    let heroes = UserHeroModel::new(1, ctx.state.db.clone());
    heroes.create_hero(3066).await.unwrap();
    sqlx::query("UPDATE heroes SET rank = 4, level = 150 WHERE user_id = 1 AND hero_id = 3066")
        .execute(ctx.state.db)
        .await
        .unwrap();
    sqlx::query("INSERT INTO items (user_id, item_id, quantity) VALUES (1, 644001, 1)")
        .execute(ctx.state.db)
        .await
        .unwrap();
    crate::handlers::inventory::on_use_item(
        &mut ctx,
        request(
            CmdId::UseItemCmd,
            UseItemRequest {
                entry: vec![M2qEntry {
                    material_id: Some(644001),
                    quantity: Some(1),
                    ..Default::default()
                }],
                target_id: Some(306601),
            },
        ),
    )
    .await
    .unwrap();
    let packets = drain(&mut receiver);
    let hero_index = packets
        .iter()
        .position(|p| {
            matches!(
                p,
                CommandPacket::Push {
                    cmd_id: CmdId::HeroHeroUpdatePushCmd,
                    ..
                }
            )
        })
        .unwrap();
    let item_index = packets
        .iter()
        .position(|p| {
            matches!(
                p,
                CommandPacket::Push {
                    cmd_id: CmdId::ItemChangePushCmd,
                    ..
                }
            )
        })
        .unwrap();
    assert!(
        hero_index < item_index,
        "the item's animation reads the updated hero model"
    );
    let CommandPacket::Push { body, .. } = &packets[hero_index] else {
        unreachable!()
    };
    let push = HeroUpdatePush::decode(&**body).unwrap();
    let hero = &push.hero_updates[0];
    assert_eq!(
        (hero.destiny_rank, hero.destiny_level, hero.destiny_stone),
        (Some(4), Some(10), Some(306601))
    );
    assert!(hero.destiny_stone_unlock.contains(&306601));
}

#[tokio::test]
async fn version4_shop_skin_purchase_persists_and_updates_the_owned_wardrobe() {
    let (mut ctx, mut receiver) = connection().await;
    let heroes = UserHeroModel::new(1, ctx.state.db.clone());
    heroes.create_hero(3155).await.unwrap();
    sqlx::query("INSERT INTO currencies (user_id, currency_id, quantity) VALUES (1, 1, 5000)")
        .execute(ctx.state.db)
        .await
        .unwrap();
    crate::handlers::store::on_buy_goods(
        &mut ctx,
        request(
            CmdId::BuyGoodsCmd,
            BuyGoodsRequest {
                store_id: 510,
                goods_id: 510079,
                num: 1,
                select_cost: None,
                deduction_item_indices: Vec::new(),
            },
        ),
    )
    .await
    .unwrap();
    let packets = drain(&mut receiver);
    assert!(packets.iter().any(|p| matches!(
        p,
        CommandPacket::Push {
            cmd_id: CmdId::HeroHeroUpdatePushCmd,
            ..
        }
    )));
    let skin = packets
        .iter()
        .find_map(|p| match p {
            CommandPacket::Push {
                cmd_id: CmdId::HeroSkinGainPushCmd,
                body,
                ..
            } => Some(HeroSkinGainPush::decode(&**body).unwrap()),
            _ => None,
        })
        .unwrap();
    assert_eq!((skin.skin_id, skin.first_gain), (Some(315503), Some(true)));
    assert!(heroes.has_skin(315503).await.unwrap());
    assert!(
        heroes
            .get(3155)
            .await
            .unwrap()
            .skin_list
            .iter()
            .any(|skin| skin.skin == 315503)
    );
    let currency: i32 =
        sqlx::query_scalar("SELECT quantity FROM currencies WHERE user_id = 1 AND currency_id = 1")
            .fetch_one(ctx.state.db)
            .await
            .unwrap();
    assert_eq!(currency, 3320);
}

#[tokio::test]
async fn new_six_star_invitation_sends_the_native_completion_push_before_reply() {
    let (mut ctx, mut receiver) = connection().await;
    database::db::game::items::add_item_quantity(ctx.state.db, 1, 401001, 1)
        .await
        .unwrap();
    crate::handlers::inventory::on_use_item(
        &mut ctx,
        request(
            CmdId::UseItemCmd,
            UseItemRequest {
                entry: vec![M2qEntry {
                    material_id: Some(401001),
                    quantity: Some(1),
                    ..Default::default()
                }],
                target_id: None,
            },
        ),
    )
    .await
    .unwrap();
    let packets = drain(&mut receiver);
    let Some(CommandPacket::Reply {
        cmd_id: CmdId::UseItemCmd,
        result_code: 0,
        ..
    }) = packets.last()
    else {
        panic!("item use must finish successfully")
    };
    let (gain_index, gain) = packets
        .iter()
        .enumerate()
        .find_map(|(i, p)| match p {
            CommandPacket::Push {
                cmd_id: CmdId::ItemSubTypeUsePushCmd,
                body,
                ..
            } => Some((i, ItemSubTypeUsePush::decode(&**body).unwrap())),
            _ => None,
        })
        .expect("native ItemRpc waits for this exact subtype push");
    assert_eq!(gain.item_id, Some(401001));
    assert_eq!(gain.num, Some(1));
    let hero: i32 = gain.msg.as_ref().unwrap().parse().unwrap();
    assert_eq!(gain.target_id, Some(hero as u64));
    assert!(packets[..gain_index].iter().any(|p| matches!(
        p,
        CommandPacket::Push {
            cmd_id: CmdId::HeroHeroUpdatePushCmd,
            ..
        }
    )));
    assert!(packets[..gain_index].iter().any(|p| matches!(
        p,
        CommandPacket::Push {
            cmd_id: CmdId::ItemChangePushCmd,
            ..
        }
    )));
    assert_eq!(
        packets
            .iter()
            .filter(|p| matches!(
                p,
                CommandPacket::Push {
                    cmd_id: CmdId::ItemSubTypeUsePushCmd,
                    ..
                }
            ))
            .count(),
        1
    );
    if let Some(dir) = std::env::var_os("ENIGMA_SUMMON_NATIVE_AUDIT") {
        std::fs::write(
            std::path::PathBuf::from(dir).join("invitation-push.json"),
            serde_json::to_vec_pretty(&gain).unwrap(),
        )
        .unwrap();
    }
}

#[tokio::test]
async fn new_six_star_invitation_from_candy_room_can_be_redeemed_after_the_big_prize() {
    let (mut ctx, mut receiver) = connection().await;
    on_act245_get_info(
        &mut ctx,
        request(
            CmdId::Act245GetInfoCmd,
            Act245GetInfoRequest {
                activity_id: Some(14021),
            },
        ),
    )
    .await
    .unwrap();
    drain(&mut receiver);
    sqlx::query("UPDATE currencies SET quantity=16 WHERE user_id=1 AND currency_id=4002")
        .execute(ctx.state.db)
        .await
        .unwrap();
    on_act245_summon(
        &mut ctx,
        request(
            CmdId::Act245SummonCmd,
            Act245SummonRequest {
                activity_id: Some(14021),
                count: Some(16),
            },
        ),
    )
    .await
    .unwrap();
    let packets = drain(&mut receiver);
    let Some(CommandPacket::Reply {
        cmd_id: CmdId::Act245SummonCmd,
        body,
        ..
    }) = packets.last()
    else {
        panic!("lottery reply")
    };
    assert!(
        Act245SummonReply::decode(&**body)
            .unwrap()
            .reward_ids
            .contains(&101)
    );
    assert_eq!(
        database::db::game::items::get_item(ctx.state.db, 1, 401001)
            .await
            .unwrap()
            .unwrap()
            .quantity,
        1
    );
    crate::handlers::inventory::on_use_item(
        &mut ctx,
        request(
            CmdId::UseItemCmd,
            UseItemRequest {
                entry: vec![M2qEntry {
                    material_id: Some(401001),
                    quantity: Some(1),
                    ..Default::default()
                }],
                target_id: None,
            },
        ),
    )
    .await
    .unwrap();
    let packets = drain(&mut receiver);
    assert!(packets.iter().any(|p| matches!(
        p,
        CommandPacket::Push {
            cmd_id: CmdId::ItemSubTypeUsePushCmd,
            ..
        }
    )));
    assert!(matches!(
        packets.last(),
        Some(CommandPacket::Reply {
            cmd_id: CmdId::UseItemCmd,
            result_code: 0,
            ..
        })
    ));
    assert_eq!(
        database::db::game::items::get_item(ctx.state.db, 1, 401001)
            .await
            .unwrap()
            .unwrap()
            .quantity,
        0
    );
}

use crate::net::context::ConnectionContext;
use crate::net::{app::AppState, outbound::CommandPacket, packet::ClientPacket, router};
use crate::util::common::send_raw_server_message;
use byteorder::{BE, ByteOrder};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{
        TcpStream,
        tcp::{OwnedReadHalf, OwnedWriteHalf},
    },
    sync::mpsc,
};

#[allow(dead_code)]
pub async fn handle_client(socket: TcpStream, state: &'static AppState) -> anyhow::Result<()> {
    let (reader, writer) = socket.into_split();
    let (outbound_tx, outbound_rx) = mpsc::channel(64);
    let write_task = tokio::spawn(write_loop(writer, outbound_rx));
    let (commands_tx, mut commands_rx) = mpsc::channel(64);
    let clock_ctx = ConnectionContext::new(outbound_tx.clone(), state);
    let read_task = tokio::spawn(read_commands(reader, commands_tx, clock_ctx));
    let mut ctx = ConnectionContext::new(outbound_tx, state);

    let result = loop {
        let Some(packet) = commands_rx.recv().await else {
            break Ok(());
        };
        if let Err(e) = router::dispatch_packet(&mut ctx, packet).await {
            tracing::error!("Dispatch error: {e}");
            read_task.abort();
            break Err(e.into());
        }
        if ctx.should_disconnect() {
            read_task.abort();
            break Ok(());
        }
    };

    drop(commands_rx);
    let read_result = read_task.await;

    let saved_player_id = if let Ok(player) = ctx.player() {
        let player_id = player.id;
        let session_lock = ctx.take_session_lock();
        let _session = match session_lock {
            Some(lock) => lock,
            None => ctx.state.lock_session(player_id).await,
        };
        if ctx.state.is_current_session(player_id, &ctx.outbound) {
            if let Err(e) =
                database::db::game::power_maker::record_logout(ctx.state.db, player_id).await
            {
                tracing::error!(
                    "Failed to record power maker logout for {}: {}",
                    player_id,
                    e
                );
            }
            if let Err(e) = ctx.save_player().await {
                tracing::error!("Failed to save player state for {}: {}", player_id, e);
            }
            ctx.park_active_battle();
            ctx.state
                .unregister_session_if_current(player_id, &ctx.outbound);
            Some(player_id)
        } else {
            None
        }
    } else {
        None
    };

    if let Some(player_id) = saved_player_id {
        tracing::warn!("Player {} disconnected and saved progress", player_id);
    }

    drop(ctx);
    write_task.await??;
    match read_result {
        Ok(result) => result?,
        Err(error) if error.is_cancelled() => {}
        Err(error) => return Err(error.into()),
    }
    result
}

// The clock reply has a fixed down-tag and does not read or mutate player state.
async fn read_commands(
    mut reader: OwnedReadHalf,
    commands: mpsc::Sender<ClientPacket>,
    mut clock_ctx: ConnectionContext,
) -> anyhow::Result<()> {
    loop {
        let mut header = [0u8; 4];
        if let Err(error) = reader.read_exact(&mut header).await {
            tracing::debug!("Client disconnected: {error}");
            return Ok(());
        }
        let packet_len = BE::read_u32(&header) as usize;
        let mut packet = vec![0u8; 4 + packet_len];
        packet[..4].copy_from_slice(&header);
        if let Err(error) = reader.read_exact(&mut packet[4..]).await {
            tracing::warn!("Failed to read packet body ({packet_len} bytes): {error}");
            return Ok(());
        }
        let packet = ClientPacket::decode(&packet)?;
        if i32::from(packet.cmd_id) == sonettobuf::CmdId::GetServerTimeCmd as i32 {
            crate::handlers::common::on_get_server_time(&mut clock_ctx, packet).await?;
        } else if commands.send(packet).await.is_err() {
            return Ok(());
        }
    }
}

async fn write_loop(
    mut writer: OwnedWriteHalf,
    mut rx: mpsc::Receiver<CommandPacket>,
) -> anyhow::Result<()> {
    while let Some(packet) = rx.recv().await {
        match packet {
            CommandPacket::Push {
                cmd_id,
                body,
                down_tag,
            } => {
                send_raw_server_message(&mut writer, cmd_id, body, 0, 255, down_tag).await?;
            }
            CommandPacket::Reply {
                cmd_id,
                body,
                result_code,
                up_tag,
                down_tag,
            } => {
                send_raw_server_message(&mut writer, cmd_id, body, result_code, up_tag, down_tag)
                    .await?;
            }
        }
    }

    writer.shutdown().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sonettobuf::CmdId;

    #[tokio::test]
    async fn time_request_is_answered_while_a_battle_command_is_waiting() {
        let data_dir = format!("{}/../data/excel2json", env!("CARGO_MANIFEST_DIR"));
        let _ = config::init(&data_dir);
        let db = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        let state = Box::leak(Box::new(AppState::new(db, config::configs::get())));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (server, _) = listener.accept().await.unwrap();
        let (reader, _writer) = server.into_split();
        let (outbound, mut packets) = mpsc::channel(4);
        let (commands, mut pending) = mpsc::channel(4);
        let task = tokio::spawn(read_commands(
            reader,
            commands,
            ConnectionContext::new(outbound, state),
        ));
        for (id, tag) in [(CmdId::AutoRoundCmd, 6), (CmdId::GetServerTimeCmd, 7)] {
            client
                .write_all(
                    &ClientPacket {
                        sequence: 0,
                        cmd_id: id as i16,
                        up_tag: tag,
                        data: Vec::new(),
                    }
                    .encode(),
                )
                .await
                .unwrap();
        }
        let response = tokio::time::timeout(std::time::Duration::from_secs(3), packets.recv())
            .await
            .unwrap();
        assert!(matches!(
            response,
            Some(CommandPacket::Reply {
                cmd_id: CmdId::GetServerTimeCmd,
                up_tag: 7,
                down_tag: 255,
                result_code: 0,
                ..
            })
        ));
        assert_eq!(
            pending.try_recv().unwrap().cmd_id,
            CmdId::AutoRoundCmd as i16
        );
        client.shutdown().await.unwrap();
        task.await.unwrap().unwrap();
    }
}

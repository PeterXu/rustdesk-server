//! Reproduces the "Use WebSocket" client registration path: open a WebSocket to
//! 21118 and send a `RegisterPk`, then print the server's `RegisterPkResponse`.
//!
//! `allow-websocket=Y` makes `connect_tcp` upgrade the rendezvous socket to
//! `ws://host:2118` (`check_ws`). `start_tcp` then sends `register_pk` over that
//! WebSocket, which the OSS server serves via `handle_listener(ws=true)` ->
//! `handle_tcp(ws=true)` — the SAME `RegisterPk` arm the TCP path uses.
//!
//! So before the fix this replied NOT_SUPPORT (registration hung), identical to
//! "Disable UDP". After the fix it replies OK.
//!
//! Over WebSocket each frame is one raw protobuf `RendezvousMessage` (the WS frame
//! is the delimiter — no `BytesCodec` length prefix), matching how the server reads
//! ws Binary frames (`handle_listener_inner`).

use hbb_common::{
    bytes::Bytes,
    futures_util::{SinkExt, StreamExt},
    protobuf::Message as _,
    rendezvous_proto::*,
    tokio::{self, time::{timeout, Duration}},
};
use tokio_tungstenite::{connect_async, tungstenite::Message};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let url = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "ws://127.0.0.1:21118".to_string());

    let mut msg = RendezvousMessage::new();
    msg.set_register_pk(RegisterPk {
        id: "654321".to_string(),
        uuid: Bytes::from(vec![0x11u8; 16]),
        pk: Bytes::from(vec![0x22u8; 32]),
        ..Default::default()
    });
    let payload = msg.write_to_bytes()?;

    let (mut ws, _resp) = connect_async(&url).await?;
    ws.send(Message::Binary(payload)).await?;

    let frame = timeout(Duration::from_secs(5), ws.next()).await?;
    let frame = match frame {
        Some(Ok(Message::Binary(b))) => b,
        Some(Ok(other)) => return Err(format!("unexpected ws message: {other:?}").into()),
        Some(Err(e)) => return Err(format!("ws error: {e}").into()),
        None => return Err("server closed the ws without a reply".into()),
    };

    let resp = RendezvousMessage::parse_from_bytes(&frame)?;
    match resp.union {
        Some(rendezvous_message::Union::RegisterPkResponse(rpr)) => {
            println!("WS RegisterPkResponse.result = {:?}", rpr.result.enum_value());
        }
        other => println!("unexpected response: {:?}", other),
    }
    Ok(())
}

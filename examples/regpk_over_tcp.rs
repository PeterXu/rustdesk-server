//! Reproduces the "Disable UDP" client registration path: connect to TCP 21116 and
//! send a `RegisterPk`, then print the server's `RegisterPkResponse`.
//!
//! Before the fix, the OSS server's `handle_tcp` answered every `RegisterPk` with
//! `NOT_SUPPORT`, so the client never confirmed its key and stayed stuck at
//! "Connecting to the RustDesk network...". After the fix it replies `OK`.
//!
//! The pk/uuid are dummy bytes on purpose: the OSS server stores them as-is during
//! registration and does not validate the key material, so this exercises the
//! identical response path the real client uses. Framing uses the same `BytesCodec`
//! the server itself uses, so the wire format matches by construction.

use hbb_common::{
    bytes::Bytes,
    bytes_codec::BytesCodec,
    futures_util::{sink::SinkExt, stream::StreamExt},
    protobuf::Message as _,
    rendezvous_proto::*,
    tokio::{
        self,
        net::TcpStream,
        time::{timeout, Duration},
    },
    tokio_util::codec::Framed,
};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let addr = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "127.0.0.1:21116".to_string());

    let mut msg = RendezvousMessage::new();
    msg.set_register_pk(RegisterPk {
        id: "123456".to_string(),
        uuid: Bytes::from(vec![0xABu8; 16]),
        pk: Bytes::from(vec![0xCDu8; 32]),
        ..Default::default()
    });
    let payload = Bytes::from(msg.write_to_bytes()?);

    let stream = TcpStream::connect(&addr).await?;
    let mut framed = Framed::new(stream, BytesCodec::new());
    framed.send(payload).await?;

    let frame = timeout(Duration::from_secs(5), framed.next()).await?;
    let frame = match frame {
        Some(Ok(b)) => b,
        Some(Err(e)) => return Err(format!("read error: {e}").into()),
        None => return Err("server closed the connection without a reply".into()),
    };

    let resp = RendezvousMessage::parse_from_bytes(&frame)?;
    match resp.union {
        Some(rendezvous_message::Union::RegisterPkResponse(rpr)) => {
            println!("RegisterPkResponse.result = {:?}", rpr.result.enum_value());
        }
        other => println!("unexpected response: {:?}", other),
    }
    Ok(())
}

//! Lists the TVs with Chromecast on this network and asks each one what it
//! is running, without opening anything on it (read only):
//!
//!     cargo run -p dissonance-core --example cast_probe
//!
//! For diagnosing the app's Cast (docs/cast.md): if a TV is missing here,
//! the app's menu will not show it either (another network, Wi-Fi client
//! isolation, the firewall blocking mDNS on UDP 5353).

use std::time::Duration;

use dissonance_core::cast::channel::{connect, read_message, write_message};
use dissonance_core::cast::discovery::scan;
use dissonance_core::cast::proto::CastMessage;
use dissonance_core::cast::session::{NS_CONNECTION, NS_RECEIVER, RECEIVER, SENDER};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let devices = tokio::task::spawn_blocking(|| scan(Duration::from_secs(4))).await??;
    if devices.is_empty() {
        println!("no TV found");
    }
    for device in devices {
        println!("{} ({}) at {} [id {}]", device.name, device.model, device.addr, device.id);
        let mut tls = match connect(device.addr).await {
            Ok(tls) => tls,
            Err(e) => {
                println!("  TLS failed: {e}");
                continue;
            }
        };
        let send = |ns: &str, body: serde_json::Value| CastMessage::new(SENDER, RECEIVER, ns, body.to_string());
        write_message(&mut tls, &send(NS_CONNECTION, serde_json::json!({ "type": "CONNECT" }))).await?;
        write_message(&mut tls, &send(NS_RECEIVER, serde_json::json!({ "type": "GET_STATUS", "requestId": 1 }))).await?;
        let status = tokio::time::timeout(Duration::from_secs(5), async {
            while let Some(msg) = read_message(&mut tls).await? {
                if msg.namespace == NS_RECEIVER {
                    return Ok::<_, anyhow::Error>(msg.payload);
                }
            }
            Ok(None)
        })
        .await;
        match status {
            Ok(Ok(Some(payload))) => println!("  status: {payload}"),
            Ok(Ok(None)) => println!("  closed without a status"),
            Ok(Err(e)) => println!("  read failed: {e}"),
            Err(_) => println!("  no status within 5 s"),
        }
        let _ = write_message(&mut tls, &send(NS_CONNECTION, serde_json::json!({ "type": "CLOSE" }))).await;
    }
    Ok(())
}

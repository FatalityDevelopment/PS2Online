//! The servers' control channel (`ps2debug.v1.Online`), on a tokio runtime of its own, with results handed back to GPUI's
//! executor.

use std::{future::Future, sync::OnceLock, time::Duration};

use tonic::transport::{Channel, Endpoint};

#[allow(clippy::all, dead_code)]
pub mod pb {
    tonic::include_proto!("ps2debug.v1");
}

fn runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name("ps2-online-client")
            .enable_all()
            .build()
            .expect("the client's runtime starts")
    })
}

/// Runs `future` on the runtime; the returned future can be awaited from GPUI's executor.
pub fn run<T: Send + 'static>(
    future: impl Future<Output = Result<T, String>> + Send + 'static,
) -> impl Future<Output = Result<T, String>> {
    let handle = runtime().spawn(future);
    async move { handle.await.map_err(|e| e.to_string())? }
}

/// Runs `future` on the runtime without waiting for it (a stream that feeds a channel).
pub fn spawn(future: impl Future<Output = ()> + Send + 'static) {
    drop(runtime().spawn(future));
}

#[derive(Clone)]
pub struct Client {
    channel: Channel,
}

impl Client {
    /// The servers' control port on this machine.
    pub async fn open(port: u16) -> Result<Self, String> {
        let endpoint = Endpoint::from_shared(format!("http://127.0.0.1:{port}"))
            .map_err(|e| e.to_string())?
            .connect_timeout(Duration::from_secs(5));
        let channel = endpoint
            .connect()
            .await
            .map_err(|e| format!("Could not connect to the server's control port {port}: {e}"))?;
        Ok(Self { channel })
    }

    fn online(&self) -> pb::online_client::OnlineClient<Channel> {
        pb::online_client::OnlineClient::new(self.channel.clone())
    }

    pub async fn status(&self) -> Result<pb::OnlineStatus, String> {
        let mut request = tonic::Request::new(pb::Empty {});
        request.set_timeout(Duration::from_secs(10));
        let reply = self.online().status(request).await;
        reply
            .map(tonic::Response::into_inner)
            .map_err(|s| format!("{:?}: {}", s.code(), s.message()))
    }

    /// The log so far, then each new line.
    pub async fn log(&self) -> Option<tonic::Streaming<pb::OnlineLogLine>> {
        let request = pb::OnlineLogRequest { backlog: true };
        self.online().log(request).await.ok().map(tonic::Response::into_inner)
    }
}

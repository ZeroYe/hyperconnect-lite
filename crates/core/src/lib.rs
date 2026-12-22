//! HyperDrop pure-Rust LAN core for Xiaomi HyperOS / Lyra file transfer & clipboard sync.
//! Zero proprietary binaries, zero OpenSSL, zero FFmpeg.
pub mod common;
pub mod config;
pub mod features;
pub mod history;
pub mod identity;
pub mod paths;
pub mod proximity;
pub mod session;
pub mod transport;

pub const DEFAULT_DEVICE_NAME: &str = "HyperDrop";
pub use hyperdrop_proto as protocol;
pub use common::{Error, Result};
pub use config::AppConfig;
pub use history::{TransferHistory, TransferRecord};
pub use identity::{Account, AccountRecord, AccountStore, Credentials, DeviceProfile, QrLogin, ServiceRegion};
pub use transport::discovery;
pub use features::{clipboard, mishare};
pub use proximity::{BleDevice, WifiCapabilities};
pub use session::{ConnectOptions, LinkKind, Session};

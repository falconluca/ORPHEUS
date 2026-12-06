//! Native model-space receiver geometry and query policy from build104319.

use serde::{Deserialize, Deserializer};

/// Receiver geometry is independent of health pools and script instances.
/// The exporter has already applied the model's reference-bone transforms.
#[derive(Clone, Debug, Deserialize)]
pub struct RaycastReceiver {
    pub model: String,
    pub resource: String,
    #[serde(default)]
    pub model_sha256: String,
    #[serde(deserialize_with = "finite_triangles")]
    pub triangles: Vec<[[f64; 3]; 3]>,
    pub default_flags: u32,
    #[serde(default)]
    pub overrides: Vec<RaycastReceiverOverride>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RaycastReceiverOverride {
    pub queries: Vec<String>,
    #[serde(rename = "m_8EB25F67")]
    pub flags_8eb25f67: Option<u32>,
    #[serde(rename = "m_C258455A")]
    pub flags_c258455a: Option<u32>,
}

impl RaycastReceiver {
    /// A volume with no default receiver response does not block ordinary
    /// shots. Explicit query overrides remain available to their own callers.
    pub fn has_default_response(&self) -> bool {
        self.default_flags != 0
    }
}

fn finite_triangles<'de, D: Deserializer<'de>>(decoder: D) -> Result<Vec<[[f64; 3]; 3]>, D::Error> {
    let triangles = Vec::<[[f64; 3]; 3]>::deserialize(decoder)?;
    if triangles.iter().flatten().flatten().any(|axis| !axis.is_finite()) {
        return Err(serde::de::Error::custom("nonfinite ray receiver geometry"));
    }
    Ok(triangles)
}

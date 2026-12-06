use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Capability { Demonstrated, ImplementedUntested, InProgress, PlatformLimited, NotImplemented }
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Feature { pub id: String, pub capability: Capability, pub evidence: String }
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CapabilityReport { pub features: Vec<Feature> }
impl CapabilityReport {
    pub fn add(&mut self, id: impl Into<String>, capability: Capability, evidence: impl Into<String>) {
        self.features.push(Feature { id: id.into(), capability, evidence: evidence.into() });
    }
}

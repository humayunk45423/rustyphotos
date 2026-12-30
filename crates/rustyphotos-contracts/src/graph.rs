//! Non-destructive edit-graph and recipe contracts (`docs/EDITOR.md`).

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{ContractsError, Result};

/// Unique node identifier within an [`EditGraph`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NodeId(pub u64);

/// All 27 blend modes specified in `docs/EDITOR.md` (`E02`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum BlendMode {
    /// Standard alpha compositing.
    #[default]
    Normal,
    /// Random pixel dissolve based on opacity.
    Dissolve,
    /// Component-wise minimum.
    Darken,
    /// Linear multiplication.
    Multiply,
    /// Color burn.
    ColorBurn,
    /// Linear burn.
    LinearBurn,
    /// Darker composite luminance color.
    DarkerColor,
    /// Component-wise maximum.
    Lighten,
    /// Screen.
    Screen,
    /// Color dodge.
    ColorDodge,
    /// Linear dodge (Add).
    LinearDodge,
    /// Lighter composite luminance color.
    LighterColor,
    /// Overlay.
    Overlay,
    /// Soft light.
    SoftLight,
    /// Hard light.
    HardLight,
    /// Vivid light.
    VividLight,
    /// Linear light.
    LinearLight,
    /// Pin light.
    PinLight,
    /// Hard mix.
    HardMix,
    /// Absolute difference.
    Difference,
    /// Exclusion.
    Exclusion,
    /// Subtract.
    Subtract,
    /// Divide.
    Divide,
    /// Preserve base luminance/saturation, apply blend hue.
    Hue,
    /// Preserve base hue/luminance, apply blend saturation.
    Saturation,
    /// Preserve base luminance, apply blend hue/saturation.
    Color,
    /// Preserve base hue/saturation, apply blend luminance.
    Luminosity,
}

/// Optional mask reference attached to an [`EditNode`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum MaskRef {
    /// Cached raster or AI mask asset keyed by hash and optional model hash.
    Asset {
        /// Content hash of the mask asset.
        asset_hash: String,
        /// Optional AI model hash that produced this mask.
        model_hash: Option<String>,
        /// Whether mask values are inverted.
        inverted: bool,
    },
    /// Parametric linear or radial gradient mask.
    Gradient {
        /// Parameter payload defined by the tools crate.
        params: Value,
    },
    /// Luminosity-range mask.
    Luminosity {
        /// Lower normalized bound `0.0..=1.0`.
        low: f32,
        /// Upper normalized bound `0.0..=1.0`.
        high: f32,
    },
}

/// A single pure, deterministic edit operation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EditNode {
    /// Unique identifier within the graph.
    pub id: NodeId,
    /// Operation type identifier (e.g., `"adjust.exposure"`, `"crop.rect"`).
    pub op_type: String,
    /// Operation parameter schema version.
    pub version: u32,
    /// Whether this node participates in rendering.
    pub enabled: bool,
    /// Serialized operation parameters.
    pub params: Value,
    /// Optional mask restricting where this node applies.
    pub mask: Option<MaskRef>,
    /// Blend mode used when compositing this node.
    pub blend: BlendMode,
    /// Normalized opacity in `0.0..=1.0`.
    pub opacity: f32,
    /// Optional AI model hash if this node consumes cached AI output.
    pub model_hash: Option<String>,
}

impl EditNode {
    /// Validates normalized invariants on this node.
    ///
    /// # Errors
    /// Returns [`ContractsError::OutOfRange`] if `opacity` is outside `0.0..=1.0` or NaN.
    pub fn validate(&self) -> Result<()> {
        if !(0.0..=1.0).contains(&self.opacity) {
            return Err(ContractsError::OutOfRange {
                name: "opacity",
                value: self.opacity,
                min: 0.0,
                max: 1.0,
            });
        }
        Ok(())
    }
}

/// Versioned non-destructive edit graph stored in sidecar/database files.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EditGraph {
    /// Schema version of this serialized graph.
    pub schema_version: u32,
    /// Ordered list of edit nodes (originals are never mutated).
    pub nodes: Vec<EditNode>,
    /// Index of the active history cursor (`0..=nodes.len()`).
    pub active_count: usize,
}

impl EditGraph {
    /// Current supported schema version.
    pub const SCHEMA_VERSION: u32 = 1;

    /// Creates an empty edit graph at the current schema version.
    pub fn empty() -> Self {
        Self {
            schema_version: Self::SCHEMA_VERSION,
            nodes: Vec::new(),
            active_count: 0,
        }
    }

    /// Validates schema version, active cursor bounds, and every node.
    ///
    /// # Errors
    /// Returns [`ContractsError`] if the schema version is unsupported or a node is invalid.
    pub fn validate(&self) -> Result<()> {
        if self.schema_version > Self::SCHEMA_VERSION {
            return Err(ContractsError::UnsupportedSchemaVersion {
                found: self.schema_version,
                max_supported: Self::SCHEMA_VERSION,
            });
        }
        if self.active_count > self.nodes.len() {
            #[allow(clippy::cast_precision_loss)]
            return Err(ContractsError::OutOfRange {
                name: "active_count",
                value: self.active_count as f32,
                min: 0.0,
                max: self.nodes.len() as f32,
            });
        }
        for node in &self.nodes {
            node.validate()?;
        }
        Ok(())
    }

    /// Serializes this graph to canonical JSON.
    ///
    /// # Errors
    /// Returns [`ContractsError::Json`] if serialization fails.
    pub fn to_json(&self) -> Result<String> {
        self.validate()?;
        Ok(serde_json::to_string_pretty(self)?)
    }

    /// Deserializes and validates a graph from JSON.
    ///
    /// # Errors
    /// Returns [`ContractsError`] on malformed JSON, future schema versions, or invalid nodes.
    pub fn from_json(json: &str) -> Result<Self> {
        let graph: Self = serde_json::from_str(json)?;
        graph.validate()?;
        Ok(graph)
    }

    /// Extracts a portable [`Recipe`] (graph minus source-specific assets).
    pub fn to_recipe(&self, name: impl Into<String>) -> Recipe {
        let portable_nodes = self
            .nodes
            .iter()
            .take(self.active_count.min(self.nodes.len()))
            .filter(|n| n.model_hash.is_none())
            .cloned()
            .collect();
        Recipe {
            name: name.into(),
            schema_version: self.schema_version,
            nodes: portable_nodes,
        }
    }
}

/// Portable edit recipe (`X02`): an edit graph without a bound source photo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Recipe {
    /// Human-readable recipe name.
    pub name: String,
    /// Schema version matching [`EditGraph::SCHEMA_VERSION`].
    pub schema_version: u32,
    /// Ordered portable operations.
    pub nodes: Vec<EditNode>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_graph_round_trip_and_validation() -> Result<()> {
        let mut graph = EditGraph::empty();
        graph.nodes.push(EditNode {
            id: NodeId(1),
            op_type: "adjust.exposure".to_owned(),
            version: 1,
            enabled: true,
            params: serde_json::json!({ "ev": 0.75 }),
            mask: None,
            blend: BlendMode::Normal,
            opacity: 1.0,
            model_hash: None,
        });
        graph.active_count = 1;

        let json = graph.to_json()?;
        let parsed = EditGraph::from_json(&json)?;
        assert_eq!(graph, parsed);

        let recipe = parsed.to_recipe("Bright");
        assert_eq!(recipe.nodes.len(), 1);
        Ok(())
    }

    #[test]
    fn rejects_invalid_opacity_and_future_schema() {
        let mut graph = EditGraph::empty();
        graph.schema_version = EditGraph::SCHEMA_VERSION + 1;
        assert!(graph.validate().is_err());

        graph.schema_version = EditGraph::SCHEMA_VERSION;
        graph.nodes.push(EditNode {
            id: NodeId(1),
            op_type: "adjust.contrast".to_owned(),
            version: 1,
            enabled: true,
            params: Value::Null,
            mask: None,
            blend: BlendMode::Normal,
            opacity: 1.5,
            model_hash: None,
        });
        assert!(graph.validate().is_err());
    }
}

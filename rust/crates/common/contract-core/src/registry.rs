//! Per-domain registry of public contracts and command trees.
//!
//! A registry is built from resources a domain owns. `contract-core` performs
//! structural validation and answers contract queries; it never carries a
//! second copy of a domain contract and never parses domain command input.

use std::collections::BTreeMap;

use crate::error::{ContractError, ContractResult};
use crate::model::{CommandNode, ContractRecord};
use crate::validation;

/// Resources one domain supplies to build its own registry.
#[derive(Debug, Clone)]
pub struct DomainResources {
    pub root_commands: Vec<CommandNode>,
    pub contracts: Vec<ContractRecord>,
}

/// Indexed command entry. `path` is the space-separated command path.
#[derive(Debug, Clone)]
pub struct CommandEntry {
    pub path: String,
    pub node: CommandNode,
}

/// Validated, immutable view of one domain's public contract surface.
#[derive(Debug, Clone)]
pub struct Registry {
    commands: BTreeMap<String, CommandEntry>,
    contracts: BTreeMap<String, ContractRecord>,
}

impl Registry {
    /// Build a registry, rejecting any structural inconsistency.
    pub fn build(resources: DomainResources) -> ContractResult<Self> {
        let mut contracts = BTreeMap::new();
        for record in resources.contracts {
            let id = record.description.id.clone();
            if contracts.insert(id.clone(), record).is_some() {
                return Err(ContractError::new(
                    "duplicate_contract_id",
                    format!("Duplicate contract ID: {id}"),
                ));
            }
        }
        let mut registry = Self {
            commands: BTreeMap::new(),
            contracts,
        };
        for root in &resources.root_commands {
            registry.index_command(root, "")?;
        }
        validation::validate(&registry)?;
        Ok(registry)
    }

    fn index_command(&mut self, node: &CommandNode, parent: &str) -> ContractResult<()> {
        let path = if parent.is_empty() {
            node.name.clone()
        } else {
            format!("{parent} {}", node.name)
        };
        if self
            .commands
            .insert(
                path.clone(),
                CommandEntry {
                    path: path.clone(),
                    node: node.clone(),
                },
            )
            .is_some()
        {
            return Err(ContractError::new(
                "duplicate_command_path",
                format!("Duplicate command path: {path}"),
            ));
        }
        for child in &node.children {
            self.index_command(child, &path)?;
        }
        Ok(())
    }

    pub fn command(&self, path: &str) -> Option<&CommandEntry> {
        self.commands.get(path)
    }

    pub fn commands(&self) -> impl Iterator<Item = &CommandEntry> {
        self.commands.values()
    }

    pub fn contract(&self, id: &str) -> Option<&ContractRecord> {
        self.contracts.get(id)
    }

    pub fn contracts(&self) -> impl Iterator<Item = &ContractRecord> {
        self.contracts.values()
    }

    /// Rebuild the public discovery index using effective model schemas.
    pub fn discovery(&self) -> ContractResult<crate::discovery::DiscoveryIndex> {
        use crate::discovery::{DescriptionKind, DiscoveryIndex, DiscoverySource};
        use crate::model::ContractKind;
        use crate::payload::{CONTRACT_DESCRIPTION_RESPONSE, OBJECT_DESCRIPTION_RESPONSE};

        let mut sources = self
            .contracts()
            .map(|record| {
                let kind = match record.description.kind {
                    ContractKind::SemanticRequest | ContractKind::GeneratedRequest => {
                        DescriptionKind::Request
                    }
                    ContractKind::Response | ContractKind::Envelope => DescriptionKind::Response,
                    ContractKind::Artifact => DescriptionKind::Artifact,
                };
                DiscoverySource::new(&record.description.id, kind, record.schema.clone())
            })
            .collect::<Vec<_>>();
        sources.extend(DiscoverySource::description_responses(
            CONTRACT_DESCRIPTION_RESPONSE,
            OBJECT_DESCRIPTION_RESPONSE,
        )?);
        DiscoveryIndex::build(sources)
    }
}

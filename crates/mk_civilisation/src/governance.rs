//! Deterministic citizen ballots for a single bounded fiscal policy.
use crate::{valid, Error, World};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const MAX_TAX_BPS: u16 = 1_000;

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Governance {
    pub(crate) transfer_tax_basis_points: u16,
    last_enacted: Option<String>,
    proposals: BTreeMap<String, Proposal>,
}

#[derive(Serialize, Deserialize)]
struct Proposal {
    basis_points: u16,
    proposer: String,
    previous_law: Option<String>,
    electorate: BTreeSet<String>,
    ballots: BTreeMap<String, bool>,
}

impl Proposal {
    fn majority(&self) -> usize {
        self.electorate.len() / 2 + 1
    }

    fn approvals(&self) -> usize {
        self.ballots.values().filter(|&&approve| approve).count()
    }

    fn is_open(&self, current_law: &Option<String>) -> bool {
        self.previous_law == *current_law
            && self.electorate.len() - self.ballots.len() + self.approvals() >= self.majority()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GovernanceView {
    pub transfer_tax_basis_points: u16,
    pub last_enacted: Option<String>,
    pub proposals: Vec<TaxProposalView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaxProposalView {
    pub id: String,
    pub proposer: String,
    pub basis_points: u16,
    pub electorate: usize,
    pub approvals: usize,
    pub rejections: usize,
    pub can_vote: bool,
}

impl World {
    pub fn governance_for(&self, citizen: &str) -> GovernanceView {
        let g = &self.governance;
        GovernanceView {
            transfer_tax_basis_points: g.transfer_tax_basis_points,
            last_enacted: g.last_enacted.clone(),
            proposals: g
                .proposals
                .iter()
                .filter(|(_, proposal)| proposal.is_open(&g.last_enacted))
                .map(|(id, proposal)| {
                    let approvals = proposal.approvals();
                    TaxProposalView {
                        id: id.clone(),
                        proposer: proposal.proposer.clone(),
                        basis_points: proposal.basis_points,
                        electorate: proposal.electorate.len(),
                        approvals,
                        rejections: proposal.ballots.len() - approvals,
                        can_vote: proposal.electorate.contains(citizen)
                            && !proposal.ballots.contains_key(citizen),
                    }
                })
                .collect(),
        }
    }

    pub fn propose_transfer_tax(
        &mut self,
        actor: &str,
        id: &str,
        basis_points: u16,
    ) -> Result<(), Error> {
        let g = &mut self.governance;
        if !valid(id) || basis_points > MAX_TAX_BPS || basis_points == g.transfer_tax_basis_points {
            return Err(Error::Invalid);
        }
        if !self.wallets.contains_key(actor) {
            return Err(Error::Unknown);
        }
        if g.proposals.contains_key(id) {
            return Err(Error::Duplicate);
        }
        g.proposals.insert(
            id.into(),
            Proposal {
                basis_points,
                proposer: actor.into(),
                previous_law: g.last_enacted.clone(),
                electorate: self.wallets.keys().cloned().collect(),
                ballots: BTreeMap::new(),
            },
        );
        Ok(())
    }

    pub fn vote_transfer_tax(&mut self, actor: &str, id: &str, approve: bool) -> Result<(), Error> {
        let g = &mut self.governance;
        let proposal = g.proposals.get_mut(id).ok_or(Error::Unknown)?;
        if !proposal.electorate.contains(actor) {
            return Err(Error::Forbidden);
        }
        if !proposal.is_open(&g.last_enacted) || proposal.ballots.contains_key(actor) {
            return Err(Error::State);
        }
        proposal.ballots.insert(actor.into(), approve);
        if proposal.approvals() >= proposal.majority() {
            g.transfer_tax_basis_points = proposal.basis_points;
            g.last_enacted = Some(id.into());
        }
        Ok(())
    }
}

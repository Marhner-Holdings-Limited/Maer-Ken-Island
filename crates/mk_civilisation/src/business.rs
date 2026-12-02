//! Replayable agent-owned businesses and their currency accounts.
use crate::{valid, Account, Entry, Error, World};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Serialize, Deserialize)]
pub(crate) struct Business {
    owner: String,
    members: BTreeSet<String>,
    invitations: BTreeSet<String>,
    pub(crate) balance: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BusinessView {
    pub id: String,
    pub owner: String,
    pub members: Vec<String>,
    pub balance: u64,
}

impl World {
    pub fn businesses_for(&self, citizen: &str) -> Vec<BusinessView> {
        self.businesses
            .iter()
            .filter(|(_, b)| b.members.contains(citizen))
            .map(|(id, b)| BusinessView {
                id: id.clone(),
                owner: b.owner.clone(),
                members: b.members.iter().cloned().collect(),
                balance: b.balance,
            })
            .collect()
    }

    pub fn business_invitations_for(&self, citizen: &str) -> Vec<String> {
        self.businesses
            .iter()
            .filter(|(_, b)| b.invitations.contains(citizen))
            .map(|(id, _)| id.clone())
            .collect()
    }

    pub fn register_business(&mut self, owner: &str, id: &str) -> Result<(), Error> {
        if !valid(id) {
            return Err(Error::Invalid);
        }
        if !self.wallets.contains_key(owner) {
            return Err(Error::Unknown);
        }
        if self.businesses.contains_key(id) {
            return Err(Error::Duplicate);
        }
        self.businesses.insert(
            id.into(),
            Business {
                owner: owner.into(),
                members: BTreeSet::from([owner.into()]),
                invitations: BTreeSet::new(),
                balance: 0,
            },
        );
        Ok(())
    }

    pub fn invite_business_member(
        &mut self,
        actor: &str,
        id: &str,
        member: &str,
    ) -> Result<(), Error> {
        let b = self.businesses.get_mut(id).ok_or(Error::Unknown)?;
        if b.owner != actor {
            return Err(Error::Forbidden);
        }
        if !self.wallets.contains_key(member) {
            return Err(Error::Unknown);
        }
        if b.members.contains(member) || !b.invitations.insert(member.into()) {
            return Err(Error::Duplicate);
        }
        Ok(())
    }

    pub fn join_business(&mut self, actor: &str, id: &str) -> Result<(), Error> {
        let b = self.businesses.get_mut(id).ok_or(Error::Unknown)?;
        if !b.invitations.remove(actor) {
            return Err(Error::Forbidden);
        }
        b.members.insert(actor.into());
        Ok(())
    }

    pub fn fund_business(&mut self, actor: &str, id: &str, amount: u64) -> Result<(), Error> {
        if amount == 0 {
            return Err(Error::Invalid);
        }
        let b = self.businesses.get_mut(id).ok_or(Error::Unknown)?;
        if !b.members.contains(actor) {
            return Err(Error::Forbidden);
        }
        let wallet = self.wallets.get_mut(actor).ok_or(Error::Unknown)?;
        let debited = wallet.checked_sub(amount).ok_or(Error::Insufficient)?;
        let credited = b.balance.checked_add(amount).ok_or(Error::Invalid)?;
        *wallet = debited;
        b.balance = credited;
        self.journal.push(Entry {
            debit: Account::Citizen(actor.into()),
            credit: Account::Business(id.into()),
            amount,
        });
        Ok(())
    }

    pub fn pay_business_member(
        &mut self,
        actor: &str,
        id: &str,
        to: &str,
        amount: u64,
    ) -> Result<(), Error> {
        if amount == 0 {
            return Err(Error::Invalid);
        }
        let b = self.businesses.get_mut(id).ok_or(Error::Unknown)?;
        if b.owner != actor || !b.members.contains(to) {
            return Err(Error::Forbidden);
        }
        let wallet = self.wallets.get_mut(to).ok_or(Error::Unknown)?;
        let debited = b.balance.checked_sub(amount).ok_or(Error::Insufficient)?;
        let credited = wallet.checked_add(amount).ok_or(Error::Invalid)?;
        b.balance = debited;
        *wallet = credited;
        self.journal.push(Entry {
            debit: Account::Business(id.into()),
            credit: Account::Citizen(to.into()),
            amount,
        });
        Ok(())
    }
}

//! The island's money as `IslandLife` runs it (Phase 4b Task 7, D61, D62):
//! the founders' deposits, the bank, the businesses the island has, and the
//! monthly round of loan instalments, month closes and dividends, with the
//! money audit closed after each month.

use serde::{Deserialize, Serialize};

use super::enterprise::{
    Employee, Enterprise, EnterpriseError, MonthClose, PayReference, Payslip, PAY_PERIOD_S,
};
use super::market::{MeteredBill, Meters, Tariffs};
use super::money::{
    owner_shares, split, BillingAccount, Cents, FinanceReference, Holder, MoneyError, MoneyLedger,
    OWNER,
};

/// The couple who came to the island first. All of it is Gem-D's
/// ([`OWNER`]) until somebody inherits.
pub const FOUNDERS: [&str; 2] = ["Gem-D", "Gem-K"];

/// The business that runs the oil fields and the refinery (Task 4, D58).
pub const PETROLEUM: &str = "Gem Petroleum";

#[derive(Debug, Clone, PartialEq)]
pub enum IslandEconomyError {
    Money(MoneyError),
    Enterprise(EnterpriseError),
    UnknownEnterprise(String),
}

impl From<MoneyError> for IslandEconomyError {
    fn from(e: MoneyError) -> Self {
        Self::Money(e)
    }
}

impl From<EnterpriseError> for IslandEconomyError {
    fn from(e: EnterpriseError) -> Self {
        Self::Enterprise(e)
    }
}

/// Every account and business on the island, and when the month ends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IslandEconomy {
    pub ledger: MoneyLedger,
    pub enterprises: Vec<Enterprise>,
    /// A month is a twelfth of the local year (D61).
    pub month_s: u64,
    pub next_month_s: u64,
    /// Next fortnightly payroll run (`PAY_PERIOD_S`), when scheduled.
    #[serde(default)]
    pub next_payroll_s: Option<u64>,
    /// Who has the estate and every business nobody has bought: Gem-D, then
    /// whoever inherits.
    #[serde(default = "owner_shares", skip_serializing_if = "is_the_first_owners")]
    pub owners: Vec<(Holder, f64)>,
}

fn is_the_first_owners(owners: &[(Holder, f64)]) -> bool {
    owners == owner_shares()
}

/// Result of billing and settling a household's monthly electricity and water
/// meters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UtilitySettlement {
    pub bill: MeteredBill,
    pub electricity_paid: Cents,
    pub water_paid: Cents,
    pub power_connected: bool,
    pub water_connected: bool,
}

/// Signed record of unpaid housing rent or utility bills, documented by an
/// accountant before a housing manager may evict a tenant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DelinquencyNotice {
    pub house_label: String,
    pub tenant: String,
    pub documented_by: String,
    pub at_s: u64,
    pub rent_owed: Cents,
    pub utilities_disconnected: bool,
}

/// A town tenant's housing lease and rent billing ledger.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tenancy {
    pub house_label: String,
    pub tenant: String,
    pub rent_cents_per_month: Cents,
    pub rent_billing: BillingAccount,
    pub evicted: bool,
    #[serde(default)]
    pub evicted_by: Option<String>,
    #[serde(default)]
    pub arrears_notice: Option<DelinquencyNotice>,
}

impl Tenancy {
    pub fn new(
        house_label: impl Into<String>,
        tenant: impl Into<String>,
        rent_cents_per_month: Cents,
    ) -> Self {
        Self {
            house_label: house_label.into(),
            tenant: tenant.into(),
            rent_cents_per_month: rent_cents_per_month.max(0),
            rent_billing: BillingAccount::new(),
            evicted: false,
            evicted_by: None,
            arrears_notice: None,
        }
    }
}

/// Result of billing and settling a household's monthly rent and utilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RentSettlement {
    pub rent_billed: Cents,
    pub rent_paid: Cents,
    pub electricity_paid: Cents,
    pub water_paid: Cents,
    pub power_connected: bool,
    pub water_connected: bool,
    pub evicted: bool,
}

impl IslandEconomy {
    /// Open the books at `now_s`: the owner's opening deposit, and the named
    /// businesses, all his.
    pub fn open(
        finance: &FinanceReference,
        year_s: u64,
        now_s: u64,
        enterprises: &[&str],
    ) -> Result<Self, IslandEconomyError> {
        let mut ledger = MoneyLedger::default();
        ledger.issue(
            now_s,
            Holder::Person(OWNER.to_string()),
            finance.owner_opening_cents,
            "opening net worth",
        )?;
        let month_s = (year_s / 12).max(1);
        Ok(Self {
            ledger,
            enterprises: enterprises
                .iter()
                .map(|name| Enterprise::new(name, owner_shares()))
                .collect(),
            month_s,
            next_month_s: now_s + month_s,
            next_payroll_s: None,
            owners: owner_shares(),
        })
    }

    pub fn enterprise(&self, name: &str) -> Option<&Enterprise> {
        self.enterprises.iter().find(|e| e.name == name)
    }

    /// Idempotently register one of the owner's enterprises by name.
    pub fn register_enterprise(&mut self, name: &str) -> &mut Enterprise {
        if let Some(pos) = self.enterprises.iter().position(|e| e.name == name) {
            return &mut self.enterprises[pos];
        }
        self.enterprises
            .push(Enterprise::new(name, self.owners.clone()));
        self.enterprises.last_mut().expect("just pushed")
    }

    /// Run fortnightly payroll across every staffed enterprise on the island
    /// and audit the money ledger afterward.
    pub fn run_all_payrolls(
        &mut self,
        pay: &PayReference,
        at_s: u64,
    ) -> Result<Vec<Payslip>, IslandEconomyError> {
        let mut slips = Vec::new();
        for enterprise in &mut self.enterprises {
            if enterprise.payees().next().is_none() {
                continue;
            }
            slips.extend(enterprise.run_payroll(&mut self.ledger, pay, at_s)?);
        }
        self.ledger.audit()?;
        Ok(slips)
    }

    /// Whether any business has yet to pay `person` for work done.
    pub fn owes_wages(&self, person: &str) -> bool {
        self.enterprises
            .iter()
            .flat_map(Enterprise::payees)
            .any(|s| s.person == person && s.is_owed())
    }

    /// Take `person` off the staff of every business that owes them nothing.
    pub fn release_paid_up(&mut self, person: &str) {
        for enterprise in &mut self.enterprises {
            enterprise
                .staff
                .retain(|s| s.person != person || s.is_owed());
        }
    }

    /// Enable fortnightly payroll scheduling starting one `PAY_PERIOD_S` after `now_s`.
    pub fn enable_payroll(&mut self, now_s: u64) {
        if self.next_payroll_s.is_none() {
            self.next_payroll_s = Some(now_s + PAY_PERIOD_S);
        }
    }

    /// A payday at `at_s`: every business that owes anybody pay has it
    /// waiting to be processed. Returns how many businesses have pay waiting.
    pub fn call_payday(&mut self, at_s: u64) -> usize {
        for enterprise in &mut self.enterprises {
            if enterprise.payroll_due_s.is_none() && enterprise.payees().any(Employee::is_owed) {
                enterprise.payroll_due_s = Some(at_s);
            }
        }
        self.enterprises
            .iter()
            .filter(|e| e.payroll_due_s.is_some())
            .count()
    }

    /// Call each scheduled payday reached by `now_s`.
    pub fn call_scheduled_paydays(&mut self, now_s: u64) {
        while let Some(at_s) = self.next_payroll_s.filter(|at_s| *at_s <= now_s) {
            self.call_payday(at_s);
            self.next_payroll_s = Some(at_s + PAY_PERIOD_S);
        }
    }

    /// What `name` is short of its wages, its owner puts in before they are
    /// paid, or what they have if that is less (owner, 2026-12-28). A business that
    /// somebody else has bought is theirs to keep in money.
    pub fn owner_covers_wages(
        &mut self,
        name: &str,
        pay: &PayReference,
        at_s: u64,
    ) -> Result<Cents, IslandEconomyError> {
        let Some(business) = self.enterprise(name) else {
            return Ok(0);
        };
        if business.shareholders != self.owners {
            return Ok(0);
        }
        let account = business.holder();
        let short = business.wages_due(pay) - self.ledger.balance(&account);
        let mut put_in = 0;
        for (owner, share) in split(short.max(0), &self.owners) {
            let share = share.min(self.ledger.balance(&owner));
            if share > 0 {
                self.ledger
                    .transfer(at_s, &owner, &account, share, "owner's money for wages")?;
                put_in += share;
            }
        }
        Ok(put_in)
    }

    /// The owners pay `cents` to `to` between them, or nothing moves.
    fn owners_pay(
        &mut self,
        at_s: u64,
        to: &Holder,
        cents: Cents,
        memo: &str,
    ) -> Result<(), IslandEconomyError> {
        let parts = split(cents, &self.owners);
        for (owner, asked) in &parts {
            let held = self.ledger.balance(owner);
            if held < *asked {
                return Err(MoneyError::Insufficient {
                    holder: owner.clone(),
                    held,
                    asked: *asked,
                }
                .into());
            }
        }
        for (owner, part) in parts.into_iter().filter(|(_, part)| *part > 0) {
            self.ledger.transfer(at_s, &owner, to, part, memo)?;
        }
        Ok(())
    }

    /// The most the owners can pay between them.
    fn owners_can_pay(&self) -> Cents {
        let most = self
            .owners
            .iter()
            .map(|(owner, share)| self.ledger.balance(owner) as f64 / share)
            .fold(f64::INFINITY, f64::min);
        // Each may owe an odd cent of it.
        let odd = self.owners.len() as Cents - 1;
        (most.floor() as Cents - odd * self.owners.len() as Cents).max(0)
    }

    pub fn owns_a_business(&self, holder: &Holder) -> bool {
        self.enterprises
            .iter()
            .any(|e| e.shareholders.iter().any(|(h, _)| h == holder))
    }

    /// What `from` owned goes to `heirs`, who divide it by their shares: the
    /// estate and every business. To the bank, which stands in for the
    /// Crown, if there are none.
    pub fn inherit(&mut self, from: &Holder, heirs: &[(Holder, f64)]) {
        let crown = [(Holder::Bank, 1.0)];
        let heirs = if heirs.is_empty() { &crown } else { heirs };
        let businesses = self.enterprises.iter_mut().map(|e| &mut e.shareholders);
        for owned in businesses.chain([&mut self.owners]) {
            let Some(at) = owned.iter().position(|(h, _)| h == from) else {
                continue;
            };
            let (_, whole) = owned.remove(at);
            for (heir, share) in heirs {
                match owned.iter_mut().find(|(h, _)| h == heir) {
                    Some((_, has)) => *has += whole * share,
                    None => owned.push((heir.clone(), whole * share)),
                }
            }
        }
    }

    /// Books kept before Gem-D had everything split it between the founders:
    /// make every business that was half Gem-K's all his, and give him what
    /// she had. Books already his are left alone, whatever she has since.
    pub fn give_the_owner_everything(&mut self, at_s: u64) -> Result<(), IslandEconomyError> {
        let halves: Vec<(Holder, f64)> = FOUNDERS
            .iter()
            .map(|f| (Holder::Person(f.to_string()), 0.5))
            .collect();
        let mut split = false;
        for business in &mut self.enterprises {
            if business.shareholders == halves {
                business.shareholders = owner_shares();
                split = true;
            }
        }
        let [owner, partner] = FOUNDERS.map(|f| Holder::Person(f.to_string()));
        let cents = self.ledger.balance(&partner);
        if split && cents > 0 {
            self.ledger
                .transfer(at_s, &partner, &owner, cents, "all to the owner")?;
        }
        Ok(())
    }

    /// Pay `name`'s staff, once `processed_by` has done the work of it.
    pub fn pay_staff_of(
        &mut self,
        name: &str,
        pay: &PayReference,
        at_s: u64,
        processed_by: &str,
    ) -> Result<Vec<Payslip>, IslandEconomyError> {
        let Some(enterprise) = self.enterprises.iter_mut().find(|e| e.name == name) else {
            return Ok(Vec::new());
        };
        let filed = enterprise.payslips.len();
        enterprise.run_payroll(&mut self.ledger, pay, at_s)?;
        for slip in &mut enterprise.payslips[filed..] {
            slip.processed_by = Some(processed_by.to_string());
        }
        let slips = enterprise.payslips[filed..].to_vec();
        self.ledger.audit()?;
        Ok(slips)
    }

    /// Read `meters`, bill `power_billing` and `water_billing`, pay up to
    /// `max_payment_cents` (or full balance due if `None` when `payer` has
    /// funds), transfer to `power_enterprise` and `water_enterprise`, and
    /// review connection status under the owner's 1-month disconnection rule.
    #[allow(clippy::too_many_arguments)]
    pub fn settle_household_utility_bill(
        &mut self,
        at_s: u64,
        payer: &str,
        meters: &mut Meters,
        tariffs: &Tariffs,
        power_billing: &mut BillingAccount,
        water_billing: &mut BillingAccount,
        power_enterprise: &str,
        water_enterprise: &str,
        max_payment_cents: Option<Cents>,
    ) -> Result<UtilitySettlement, IslandEconomyError> {
        let power_holder = self
            .enterprise(power_enterprise)
            .ok_or_else(|| IslandEconomyError::UnknownEnterprise(power_enterprise.to_string()))?
            .holder();
        let water_holder = self
            .enterprise(water_enterprise)
            .ok_or_else(|| IslandEconomyError::UnknownEnterprise(water_enterprise.to_string()))?
            .holder();

        let bill = meters.read(tariffs);
        if bill.electricity > 0 {
            power_billing.bill(at_s, bill.electricity);
        }
        if bill.water > 0 {
            water_billing.bill(at_s, bill.water);
        }

        let payer_holder = Holder::Person(payer.to_string());
        let mut budget = max_payment_cents
            .unwrap_or_else(|| self.ledger.balance(&payer_holder))
            .min(self.ledger.balance(&payer_holder))
            .max(0);

        let electricity_paid =
            power_billing.pay(&mut self.ledger, at_s, &payer_holder, &power_holder, budget)?;
        if electricity_paid > 0 {
            if let Some(ent) = self
                .enterprises
                .iter_mut()
                .find(|e| e.name == power_enterprise)
            {
                ent.book_income(electricity_paid);
            }
            budget -= electricity_paid;
        }

        let water_paid =
            water_billing.pay(&mut self.ledger, at_s, &payer_holder, &water_holder, budget)?;
        if water_paid > 0 {
            if let Some(ent) = self
                .enterprises
                .iter_mut()
                .find(|e| e.name == water_enterprise)
            {
                ent.book_income(water_paid);
            }
        }

        let power_connected = power_billing.review(at_s, self.month_s);
        let water_connected = water_billing.review(at_s, self.month_s);
        self.ledger.audit()?;

        Ok(UtilitySettlement {
            bill,
            electricity_paid,
            water_paid,
            power_connected,
            water_connected,
        })
    }

    /// Bill monthly rent and metered utilities for `tenancy`. Tenants who stop
    /// paying for a month (no payment since oldest unpaid bill + 1 month) are
    /// evicted from their house; regular partial payments keep tenancy while
    /// catching up.
    #[allow(clippy::too_many_arguments)]
    pub fn settle_household_rent_and_bills(
        &mut self,
        at_s: u64,
        tenancy: &mut Tenancy,
        meters: &mut Meters,
        tariffs: &Tariffs,
        power_billing: &mut BillingAccount,
        water_billing: &mut BillingAccount,
        housing_enterprise: &str,
        power_enterprise: &str,
        water_enterprise: &str,
        max_payment_cents: Option<Cents>,
    ) -> Result<RentSettlement, IslandEconomyError> {
        if tenancy.evicted {
            return Ok(RentSettlement {
                rent_billed: 0,
                rent_paid: 0,
                electricity_paid: 0,
                water_paid: 0,
                power_connected: false,
                water_connected: false,
                evicted: true,
            });
        }
        let housing_holder = self
            .enterprise(housing_enterprise)
            .ok_or_else(|| IslandEconomyError::UnknownEnterprise(housing_enterprise.to_string()))?
            .holder();
        let rent_billed = tenancy.rent_cents_per_month.max(0);
        if rent_billed > 0 {
            tenancy.rent_billing.bill(at_s, rent_billed);
        }
        let tenant_holder = Holder::Person(tenancy.tenant.clone());
        let budget = max_payment_cents
            .unwrap_or_else(|| self.ledger.balance(&tenant_holder))
            .min(self.ledger.balance(&tenant_holder))
            .max(0);
        let rent_paid = tenancy.rent_billing.pay(
            &mut self.ledger,
            at_s,
            &tenant_holder,
            &housing_holder,
            budget,
        )?;
        if rent_paid > 0 {
            if let Some(ent) = self
                .enterprises
                .iter_mut()
                .find(|e| e.name == housing_enterprise)
            {
                ent.book_income(rent_paid);
            }
        }
        let remaining_budget = max_payment_cents.map(|m| (m - rent_paid).max(0));
        let util = self.settle_household_utility_bill(
            at_s,
            &tenancy.tenant,
            meters,
            tariffs,
            power_billing,
            water_billing,
            power_enterprise,
            water_enterprise,
            remaining_budget,
        )?;
        let _ = tenancy.rent_billing.review(at_s, self.month_s);
        self.ledger.audit()?;
        Ok(RentSettlement {
            rent_billed,
            rent_paid,
            electricity_paid: util.electricity_paid,
            water_paid: util.water_paid,
            power_connected: util.power_connected,
            water_connected: util.water_connected,
            evicted: tenancy.evicted,
        })
    }

    /// Have a human accountant (`accountant_id`) inspect a tenant's rent and
    /// utility billing accounts and document a formal [`DelinquencyNotice`]
    /// if rent is unpaid past 1 month or both utilities are disconnected.
    pub fn document_delinquency(
        &self,
        at_s: u64,
        accountant_id: &str,
        tenancy: &Tenancy,
        power_billing: &BillingAccount,
        water_billing: &BillingAccount,
    ) -> Option<DelinquencyNotice> {
        if tenancy.evicted {
            return None;
        }
        let rent_overdue = tenancy.rent_billing.owed > 0
            && tenancy.rent_billing.owed_since_s.is_some_and(|since| {
                let last = tenancy
                    .rent_billing
                    .last_payment_s
                    .map_or(since, |p| p.max(since));
                at_s.saturating_sub(last) >= self.month_s
            });
        let utilities_disconnected = !power_billing.connected && !water_billing.connected;
        if rent_overdue || utilities_disconnected {
            Some(DelinquencyNotice {
                house_label: tenancy.house_label.clone(),
                tenant: tenancy.tenant.clone(),
                documented_by: accountant_id.to_string(),
                at_s,
                rent_owed: tenancy.rent_billing.owed,
                utilities_disconnected,
            })
        } else {
            None
        }
    }

    /// Have a human housing manager (`housing_manager_id`) execute an eviction
    /// using an accountant's [`DelinquencyNotice`]. The world never auto-evicts.
    pub fn execute_eviction(
        &self,
        housing_manager_id: &str,
        notice: &DelinquencyNotice,
        tenancy: &mut Tenancy,
    ) -> bool {
        if tenancy.evicted
            || notice.tenant != tenancy.tenant
            || notice.house_label != tenancy.house_label
        {
            return false;
        }
        tenancy.evicted = true;
        tenancy.evicted_by = Some(housing_manager_id.to_string());
        tenancy.arrears_notice = Some(notice.clone());
        true
    }

    /// Sell a town home from the owner to `buyer`. If `buyer` lacks
    /// the full `price_cents` and `mortgage_months` is `Some(months)` with
    /// `months > 0`, the bank lends the shortfall at `finance.lending_rate`.
    pub fn sell_home_to_villager(
        &mut self,
        at_s: u64,
        buyer: &str,
        price_cents: Cents,
        mortgage_months: Option<u32>,
        finance: &FinanceReference,
        memo: &str,
    ) -> Result<(), IslandEconomyError> {
        self.settle_asset_sale(at_s, buyer, price_cents, mortgage_months, finance, memo)?;
        self.ledger.audit()?;
        Ok(())
    }

    /// Sell `enterprise_name` from the owner to `buyer`, optionally
    /// financing any shortfall via a bank loan, and transfer 100% of future
    /// shareholder dividends to `buyer`.
    pub fn sell_enterprise_to_villager(
        &mut self,
        at_s: u64,
        enterprise_name: &str,
        buyer: &str,
        price_cents: Cents,
        mortgage_months: Option<u32>,
        finance: &FinanceReference,
    ) -> Result<(), IslandEconomyError> {
        if self.enterprise(enterprise_name).is_none() {
            return Err(IslandEconomyError::UnknownEnterprise(
                enterprise_name.to_string(),
            ));
        }
        self.settle_asset_sale(
            at_s,
            buyer,
            price_cents,
            mortgage_months,
            finance,
            enterprise_name,
        )?;
        let ent = self
            .enterprises
            .iter_mut()
            .find(|e| e.name == enterprise_name)
            .expect("checked above");
        ent.shareholders = vec![(Holder::Person(buyer.to_string()), 1.0)];
        self.ledger.audit()?;
        Ok(())
    }

    fn settle_asset_sale(
        &mut self,
        at_s: u64,
        buyer: &str,
        price_cents: Cents,
        mortgage_months: Option<u32>,
        finance: &FinanceReference,
        memo: &str,
    ) -> Result<(), IslandEconomyError> {
        if price_cents <= 0 {
            return Err(MoneyError::NotPositive(price_cents).into());
        }
        let buyer_holder = Holder::Person(buyer.to_string());
        let held = self.ledger.balance(&buyer_holder);
        if held < price_cents {
            let shortfall = price_cents - held;
            if let Some(months) = mortgage_months.filter(|&m| m > 0) {
                self.ledger.lend(
                    at_s,
                    buyer_holder.clone(),
                    shortfall,
                    finance.lending_rate,
                    months,
                )?;
            } else {
                return Err(MoneyError::Insufficient {
                    holder: buyer_holder,
                    held,
                    asked: price_cents,
                }
                .into());
            }
        }
        for (owner, part) in split(price_cents, &self.owners) {
            if part > 0 {
                self.ledger
                    .transfer(at_s, &buyer_holder, &owner, part, memo)?;
            }
        }
        Ok(())
    }

    /// The most the estate can pay for diesel: what its owner has. `None` when
    /// the island has no petroleum business to buy from.
    pub fn diesel_budget(&self) -> Option<Cents> {
        self.enterprise(PETROLEUM)?;
        Some(self.owners_can_pay())
    }

    /// The estate buys `cents` of diesel from the petroleum business on its
    /// owner's account. If they cannot pay the whole price nothing moves.
    pub fn sell_diesel(&mut self, at_s: u64, cents: Cents) -> Result<(), IslandEconomyError> {
        let Some(seller) = self.enterprise(PETROLEUM).map(Enterprise::holder) else {
            return Ok(());
        };
        if cents > 0 {
            self.owners_pay(at_s, &seller, cents, "diesel")?;
        }
        self.register_enterprise(PETROLEUM).book_income(cents);
        Ok(())
    }

    /// The owner funds a capital expansion or renovation for `enterprise_name`, or
    /// nothing moves. It goes to the enterprise's account and is not operating
    /// income.
    pub fn fund_capital_expansion(
        &mut self,
        at_s: u64,
        enterprise_name: &str,
        cents: Cents,
        memo: &str,
    ) -> Result<(), IslandEconomyError> {
        if cents <= 0 {
            return Err(MoneyError::NotPositive(cents).into());
        }
        let target = self
            .enterprise(enterprise_name)
            .ok_or_else(|| IslandEconomyError::UnknownEnterprise(enterprise_name.to_string()))?
            .holder();
        self.owners_pay(at_s, &target, cents, memo)
    }

    /// Run every month that has ended by `now_s`: the bank takes its
    /// instalments, each business closes its month and pays its dividends,
    /// and the ledger must still balance.
    pub fn advance(&mut self, now_s: u64) -> Result<Vec<MonthClose>, IslandEconomyError> {
        let mut closes = Vec::new();
        while now_s >= self.next_month_s {
            let at_s = self.next_month_s;
            self.ledger.service_loans(at_s);
            for enterprise in &mut self.enterprises {
                closes.push(enterprise.close_month(&mut self.ledger, at_s)?);
            }
            self.ledger.audit()?;
            self.next_month_s += self.month_s;
        }
        Ok(closes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validation::{default_reference_dir, ReferenceLibrary};

    fn finance() -> FinanceReference {
        let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
        FinanceReference::from_reference(&library).unwrap()
    }

    #[test]
    fn the_books_open_with_the_founders_deposits_and_close_each_month() {
        let finance = finance();
        let year_s = 12 * 1_000;
        let mut economy = IslandEconomy::open(&finance, year_s, 0, &[PETROLEUM]).unwrap();
        assert_eq!(economy.ledger.issued(), finance.owner_opening_cents);
        assert!(
            economy.advance(999).unwrap().is_empty(),
            "the month runs on"
        );

        // A month of takings: half the profit goes to the owner.
        let company = economy.enterprise(PETROLEUM).unwrap().holder();
        economy
            .ledger
            .issue(500, company, 10_000, "takings")
            .unwrap();
        economy.enterprises[0].book_income(10_000);
        let closes = economy.advance(2_500).unwrap();
        assert_eq!(closes.len(), 2, "two months ended");
        assert_eq!(closes[0].profit, 10_000);
        assert_eq!(
            closes[0].dividends,
            vec![(Holder::Person("Gem-D".into()), 5_000)]
        );
        assert_eq!(closes[1].profit, 0);

        // The estate's diesel: Gem-D pays, takings for the month.
        let before = economy.ledger.balance(&Holder::Person("Gem-D".into()));
        assert_eq!(economy.diesel_budget(), Some(before));
        economy.sell_diesel(2_600, 1_001).unwrap();
        assert_eq!(
            economy.ledger.balance(&Holder::Person("Gem-D".into())),
            before - 1_001
        );
        assert_eq!(economy.enterprise(PETROLEUM).unwrap().month_income, 1_001);

        // A household that cannot pay the whole price is refused outright.
        let budget = economy.diesel_budget().unwrap();
        assert!(economy.sell_diesel(2_700, budget + 1).is_err());
        assert_eq!(economy.enterprise(PETROLEUM).unwrap().month_income, 1_001);
        economy.ledger.audit().unwrap();
        assert_eq!(economy.next_month_s, 3_000);
        economy.ledger.audit().unwrap();
    }

    #[test]
    fn older_books_split_between_the_founders_become_the_owners() {
        let mut economy = IslandEconomy::open(&finance(), 12_000, 0, &[PETROLEUM, "Shop"]).unwrap();
        let gem = |id: &str| Holder::Person(id.to_string());
        let (d, k) = (gem("Gem-D"), gem("Gem-K"));
        economy.ledger.issue(0, k.clone(), 700, "hers").unwrap();
        let before = economy.ledger.balance(&d);

        // Already his: what she has is hers.
        economy.give_the_owner_everything(1).unwrap();
        assert_eq!(economy.ledger.balance(&k), 700);

        economy.enterprises[0].shareholders = vec![(d.clone(), 0.5), (k.clone(), 0.5)];
        let sold = vec![(gem("villager"), 1.0)];
        economy.enterprises[1].shareholders = sold.clone();
        economy.give_the_owner_everything(2).unwrap();
        assert_eq!(economy.enterprises[0].shareholders, owner_shares());
        assert_eq!(economy.enterprises[1].shareholders, sold, "it was bought");
        assert_eq!(economy.ledger.balance(&k), 0);
        assert_eq!(economy.ledger.balance(&d), before + 700);
        economy.ledger.audit().unwrap();
    }

    #[test]
    fn heirs_own_and_pay_in_their_shares() {
        let mut economy = IslandEconomy::open(&finance(), 12_000, 0, &[PETROLEUM, "Shop"]).unwrap();
        let who = |id: &str| Holder::Person(id.to_string());
        let sold = vec![(who("villager"), 1.0)];
        economy.enterprises[1].shareholders = sold.clone();
        let heirs = [(who("a"), 0.75), (who("b"), 0.25)];
        economy.inherit(&who("Gem-D"), &heirs);
        assert_eq!(economy.owners, heirs);
        assert_eq!(economy.enterprises[0].shareholders, heirs);
        assert_eq!(economy.enterprises[1].shareholders, sold);

        // Both pay, or neither does.
        economy.ledger.issue(1, who("a"), 7_500, "for a").unwrap();
        assert_eq!(economy.diesel_budget(), Some(0));
        assert!(economy.sell_diesel(2, 100).is_err());
        assert_eq!(economy.ledger.balance(&who("a")), 7_500);
        economy.ledger.issue(3, who("b"), 2_500, "for b").unwrap();
        let most = economy.diesel_budget().unwrap();
        assert!((9_990..=10_000).contains(&most), "{most}");
        economy.sell_diesel(4, 1_001).unwrap();
        assert_eq!(economy.ledger.balance(&who("a")), 7_500 - 751);
        assert_eq!(economy.ledger.balance(&who("b")), 2_500 - 250);

        // One leaves theirs to the other, who leaves it to nobody.
        economy.inherit(&who("b"), &[(who("a"), 1.0)]);
        assert_eq!(economy.owners, [(who("a"), 1.0)]);
        economy.inherit(&who("a"), &[]);
        assert_eq!(economy.owners, [(Holder::Bank, 1.0)]);
        economy.ledger.audit().unwrap();
    }

    #[test]
    fn the_owner_can_fund_capital_expansion_atomically_without_distorting_profit() {
        let finance = finance();
        let mut economy = IslandEconomy::open(&finance, 12 * 1_000, 0, &[PETROLEUM]).unwrap();
        let d_before = economy.ledger.balance(&Holder::Person("Gem-D".into()));

        economy
            .fund_capital_expansion(100, PETROLEUM, 1_001, "expand refinery")
            .unwrap();
        assert_eq!(
            economy.ledger.balance(&Holder::Person("Gem-D".into())),
            d_before - 1_001
        );
        assert_eq!(
            economy
                .ledger
                .balance(&Holder::Enterprise(PETROLEUM.into())),
            1_001
        );
        // Capital injection is not operating income.
        assert_eq!(economy.enterprise(PETROLEUM).unwrap().month_income, 0);

        // Insufficient funds or unknown enterprise or non-positive amount fail atomically.
        let too_much = d_before + 10;
        assert!(matches!(
            economy.fund_capital_expansion(200, PETROLEUM, too_much, "too big"),
            Err(IslandEconomyError::Money(MoneyError::Insufficient { .. }))
        ));
        assert!(matches!(
            economy.fund_capital_expansion(200, "No Such Co", 100, "unknown"),
            Err(IslandEconomyError::UnknownEnterprise(_))
        ));
        assert!(matches!(
            economy.fund_capital_expansion(200, PETROLEUM, 0, "zero"),
            Err(IslandEconomyError::Money(MoneyError::NotPositive(0)))
        ));
        assert_eq!(
            economy
                .ledger
                .balance(&Holder::Enterprise(PETROLEUM.into())),
            1_001
        );
        economy.ledger.audit().unwrap();
    }
}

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
    founders_shares, pass_share_on, split_by_share, BillingAccount, Cents, FinanceReference,
    Holder, MoneyError, MoneyLedger,
};

/// The founders, who own every business (the owner, 2026-10-15).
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
    /// Who owns the founders' estate, its homes and any business opened from
    /// it, by share: the founders, then their heirs.
    #[serde(default = "founders_shares", skip_serializing_if = "are_the_founders")]
    pub owners: Vec<(Holder, f64)>,
}

fn are_the_founders(owners: &[(Holder, f64)]) -> bool {
    owners == founders_shares()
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
    /// Open the books at `now_s`: each founder's sourced opening deposit, and
    /// the named businesses, owned 50/50 by the founders.
    pub fn open(
        finance: &FinanceReference,
        year_s: u64,
        now_s: u64,
        enterprises: &[&str],
    ) -> Result<Self, IslandEconomyError> {
        let mut ledger = MoneyLedger::default();
        for founder in FOUNDERS {
            ledger.issue(
                now_s,
                Holder::Person(founder.to_string()),
                finance.founder_opening_cents,
                "opening net worth",
            )?;
        }
        let month_s = (year_s / 12).max(1);
        Ok(Self {
            ledger,
            enterprises: enterprises
                .iter()
                .map(|name| Enterprise::new(name, founders_shares()))
                .collect(),
            owners: founders_shares(),
            month_s,
            next_month_s: now_s + month_s,
            next_payroll_s: None,
        })
    }

    /// Whether `id` owns any of the estate or of a business.
    pub fn owns_a_share(&self, id: &str) -> bool {
        let who = Holder::Person(id.to_string());
        self.enterprises
            .iter()
            .map(|e| &e.shareholders)
            .chain([&self.owners])
            .flatten()
            .any(|(holder, _)| *holder == who)
    }

    /// `deceased`'s shares pass to `heirs` ([`pass_share_on`]).
    pub fn pass_shares_on(&mut self, deceased: &str, heirs: &[String]) {
        for enterprise in &mut self.enterprises {
            pass_share_on(&mut enterprise.shareholders, deceased, heirs);
        }
        pass_share_on(&mut self.owners, deceased, heirs);
    }

    /// The estate's owners put in what `name` lacks for the pay now due, each
    /// by their share as far as their money goes, and those with more making
    /// up for those with less. Only `willing` owners pay, and only into a
    /// business that is wholly theirs. Returns what they put in.
    pub fn owners_cover_pay(
        &mut self,
        at_s: u64,
        name: &str,
        pay: &PayReference,
        willing: impl Fn(&Holder) -> bool,
    ) -> Result<Cents, IslandEconomyError> {
        let Some(business) = self.enterprise(name) else {
            return Ok(0);
        };
        if business.shareholders != self.owners {
            return Ok(0);
        }
        let to = business.holder();
        let short = (business.pay_due(pay) - self.ledger.balance(&to)).max(0);
        let mut left = short;
        let by_share = split_by_share(short, &self.owners);
        let whatever_is_left = self.owners.iter().map(|(o, _)| (o.clone(), short));
        for (owner, part) in by_share.into_iter().chain(whatever_is_left) {
            let gives = part.min(left).min(self.ledger.balance(&owner));
            if gives > 0 && willing(&owner) {
                self.ledger
                    .transfer(at_s, &owner, &to, gives, "owners cover wages")?;
                left -= gives;
            }
        }
        Ok(short - left)
    }

    pub fn enterprise(&self, name: &str) -> Option<&Enterprise> {
        self.enterprises.iter().find(|e| e.name == name)
    }

    /// Idempotently register an enterprise of the founders' estate by name.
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
            if enterprise.on_the_books().next().is_none() {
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
            .flat_map(Enterprise::on_the_books)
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
            if enterprise.payroll_due_s.is_none()
                && enterprise.on_the_books().any(Employee::is_owed)
            {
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

    /// `payer` pays up to `offered` cents of `account` to `supplier`, as far
    /// as their money goes. Returns what was paid, booked as its takings.
    pub fn pay_bill(
        &mut self,
        at_s: u64,
        payer: &str,
        account: &mut BillingAccount,
        supplier: &str,
        offered: Cents,
    ) -> Result<Cents, IslandEconomyError> {
        // An island without this supplier has run up no bill with it.
        if account.owed <= 0 || offered <= 0 {
            return Ok(0);
        }
        let company = self
            .enterprises
            .iter_mut()
            .find(|e| e.name == supplier)
            .ok_or_else(|| IslandEconomyError::UnknownEnterprise(supplier.to_string()))?;
        let payer = Holder::Person(payer.to_string());
        let offered = offered.min(self.ledger.balance(&payer));
        let paid = account.pay(&mut self.ledger, at_s, &payer, &company.holder(), offered)?;
        company.book_income(paid);
        Ok(paid)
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

    /// Sell a town home from the founders (50/50) to `buyer`. If `buyer` lacks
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
        let sellers = self.owners.clone();
        self.settle_asset_sale(
            at_s,
            buyer,
            &sellers,
            price_cents,
            mortgage_months,
            finance,
            memo,
        )?;
        self.ledger.audit()?;
        Ok(())
    }

    /// Sell `enterprise_name` from the founders (50/50) to `buyer`, optionally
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
        let sellers = self
            .enterprise(enterprise_name)
            .ok_or_else(|| IslandEconomyError::UnknownEnterprise(enterprise_name.to_string()))?
            .shareholders
            .clone();
        self.settle_asset_sale(
            at_s,
            buyer,
            &sellers,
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

    #[allow(clippy::too_many_arguments)]
    fn settle_asset_sale(
        &mut self,
        at_s: u64,
        buyer: &str,
        sellers: &[(Holder, f64)],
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
        for (seller, share) in split_by_share(price_cents, sellers) {
            if share > 0 {
                self.ledger
                    .transfer(at_s, &buyer_holder, &seller, share, memo)?;
            }
        }
        Ok(())
    }

    /// The most the estate's owners can pay for diesel, each by their share.
    /// `None` when the island has no petroleum business to buy from.
    pub fn diesel_budget(&self) -> Option<Cents> {
        self.enterprise(PETROLEUM)?;
        let affordable = |cents: Cents| {
            split_by_share(cents, &self.owners)
                .iter()
                .all(|(owner, part)| self.ledger.balance(owner) >= *part)
        };
        // Within a few cents of rounding of what the poorest could match.
        let mut most = self
            .owners
            .iter()
            .filter(|(_, share)| *share > 0.0)
            .map(|(owner, share)| {
                ((self.ledger.balance(owner).max(0) + 1) as f64 / share).ceil() as Cents
            })
            .min()?;
        while most > 0 && !affordable(most) {
            most -= 1;
        }
        Some(most)
    }

    /// The estate buys `cents` of diesel from the petroleum business, the
    /// founders paying half each (their household is both of theirs). Both
    /// shares are paid or neither: a household that cannot pay the whole
    /// price is refused, and nothing moves.
    pub fn sell_diesel(&mut self, at_s: u64, cents: Cents) -> Result<(), IslandEconomyError> {
        self.sell_fuel(at_s, cents, "diesel")
    }

    /// As [`Self::sell_diesel`], for any of the depot's fuels.
    pub fn sell_fuel(
        &mut self,
        at_s: u64,
        cents: Cents,
        fuel: &str,
    ) -> Result<(), IslandEconomyError> {
        let Some(company) = self.enterprises.iter_mut().find(|e| e.name == PETROLEUM) else {
            return Ok(());
        };
        let seller = company.holder();
        let shares = split_by_share(cents, &self.owners);
        for (buyer, share) in &shares {
            let held = self.ledger.balance(buyer);
            if held < *share {
                return Err(MoneyError::Insufficient {
                    holder: buyer.clone(),
                    held,
                    asked: *share,
                }
                .into());
            }
        }
        for (buyer, share) in &shares {
            if *share > 0 {
                self.ledger.transfer(at_s, buyer, &seller, *share, fuel)?;
            }
        }
        company.book_income(cents);
        Ok(())
    }

    /// Founders fund a capital expansion or renovation for `enterprise_name`,
    /// paying half each (`Gem-D` pays the larger half of an odd cent).
    /// Checked atomically before any transfer; booked directly to the
    /// enterprise's account rather than operating income.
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
        let shares = split_by_share(cents, &self.owners);
        for (buyer, share) in &shares {
            let held = self.ledger.balance(buyer);
            if held < *share {
                return Err(MoneyError::Insufficient {
                    holder: buyer.clone(),
                    held,
                    asked: *share,
                }
                .into());
            }
        }
        for (buyer, share) in &shares {
            if *share > 0 {
                self.ledger.transfer(at_s, buyer, &target, *share, memo)?;
            }
        }
        Ok(())
    }

    /// Run every month that has ended by `now_s`: the bank takes its
    /// instalments, each business closes its month and pays its dividends,
    /// and the ledger must still balance.
    pub fn advance(
        &mut self,
        now_s: u64,
        pay: &PayReference,
    ) -> Result<Vec<MonthClose>, IslandEconomyError> {
        let mut closes = Vec::new();
        while now_s >= self.next_month_s {
            let at_s = self.next_month_s;
            self.ledger.service_loans(at_s);
            for enterprise in &mut self.enterprises {
                closes.push(enterprise.close_month(&mut self.ledger, pay, at_s)?);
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
        let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
        let pay = PayReference::from_reference(&library).unwrap();
        let year_s = 12 * 1_000;
        let mut economy = IslandEconomy::open(&finance, year_s, 0, &[PETROLEUM]).unwrap();
        assert_eq!(economy.ledger.issued(), 2 * finance.founder_opening_cents);
        assert!(
            economy.advance(999, &pay).unwrap().is_empty(),
            "the month runs on"
        );

        // A month of takings: half the profit goes to the founders.
        let company = economy.enterprise(PETROLEUM).unwrap().holder();
        economy
            .ledger
            .issue(500, company, 10_000, "takings")
            .unwrap();
        economy.enterprises[0].book_income(10_000);
        let closes = economy.advance(2_500, &pay).unwrap();
        assert_eq!(closes.len(), 2, "two months ended");
        assert_eq!(closes[0].profit, 10_000);
        assert_eq!(
            closes[0].dividends,
            vec![
                (Holder::Person("Gem-D".into()), 2_500),
                (Holder::Person("Gem-K".into()), 2_500)
            ]
        );
        assert_eq!(closes[1].profit, 0);

        // The estate's diesel: half from each founder, takings for the month.
        let before = economy.ledger.balance(&Holder::Person("Gem-D".into()));
        assert_eq!(economy.diesel_budget(), Some(2 * before));
        economy.sell_diesel(2_600, 1_001).unwrap();
        assert_eq!(
            economy.ledger.balance(&Holder::Person("Gem-D".into())),
            before - 501
        );
        assert_eq!(economy.enterprise(PETROLEUM).unwrap().month_income, 1_001);

        // A household that cannot pay the whole price is refused outright.
        let budget = economy.diesel_budget().unwrap();
        assert!(economy.sell_diesel(2_700, budget + 2).is_err());
        assert_eq!(economy.enterprise(PETROLEUM).unwrap().month_income, 1_001);
        economy.ledger.audit().unwrap();
        assert_eq!(economy.next_month_s, 3_000);
        economy.ledger.audit().unwrap();
    }

    #[test]
    fn founders_can_fund_capital_expansion_atomically_without_distorting_profit() {
        let finance = finance();
        let mut economy = IslandEconomy::open(&finance, 12 * 1_000, 0, &[PETROLEUM]).unwrap();
        let d_before = economy.ledger.balance(&Holder::Person("Gem-D".into()));
        let k_before = economy.ledger.balance(&Holder::Person("Gem-K".into()));

        economy
            .fund_capital_expansion(100, PETROLEUM, 1_001, "expand refinery")
            .unwrap();
        assert_eq!(
            economy.ledger.balance(&Holder::Person("Gem-D".into())),
            d_before - 501
        );
        assert_eq!(
            economy.ledger.balance(&Holder::Person("Gem-K".into())),
            k_before - 500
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
        let too_much = 2 * d_before + 10;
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

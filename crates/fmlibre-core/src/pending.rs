//! The moves agreed for a later day: listing them, changing one and calling one off, until the game makes them.
//!
//! The transfer manager lists the moves due, the game's own and the editor's alike: each names the player, the day and
//! the number of the offer agreed (see `arranged.rs`). On a Steam save of October 2033 the game had 132 of its own, due
//! from 10 November 2033 to 25 December 2034. The offer holds the clubs, the fee and what else they agreed; the entry of
//! the player that waits for it (state 2, the same number) holds the contract he is to have.
//!
//! A change goes where the game keeps the value: the day into the move due, the offer and the start of the contract;
//! the fee into the offer; the wage and the end into the contract; what else the clubs agree into a new payment record,
//! which goes on with what the editor does not name of the old one (see `payment.rs`). Calling one off leaves it as the
//! game leaves a deal it calls off, the offer and the entry in their called-off states, and takes the move out of the
//! list of those due. An undo of either looks at the move first: a change goes back while the move waits, and one called
//! off is put at the end of the list as it is then, as other moves have been agreed and made since.

use fmlibre_mem::is_user_pointer;

use crate::arranged::{AGREED, BOUGHT_FOR, LOAN_OFFER, OPTIONAL_FUTURE_FEE, OfferClasses, WAITING};
use crate::competitions::CompetitionRows;
use crate::date::FmDate;
use crate::edit::Kind;
use crate::payment::{TransferClauses, check_clauses, clauses_fit};
use crate::players::PlayerSummary;
use crate::profile::TransfersLayout;
use crate::session::Session;
use crate::signing::default_expiry;
use crate::transfer::{MAX_FEE, MoveError, MoveTerms, Patch, Patches, PointerList, removal_patches};

/// An offer's kind for a free move at the end of a contract.
const FREE_OFFER: u8 = 8;

/// The last day of the contract he signs when a loan with a mandatory fee ends on `until`, which has `ends`: that, or a
/// later one where he would hardly play under it, as when the loan is arranged.
fn bought_until(until: FmDate, ends: i64) -> i64 {
    if ends < until.plus_days(BOUGHT_FOR).to_number() { default_expiry(until) } else { ends }
}

/// What a move agreed for a later day is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingKind {
    Transfer,
    /// A free move once his contract has run out.
    EndOfContract,
    Loan,
}

/// The terms of a loan agreed for a later day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingLoan {
    /// The part of his wage the club he joins pays, in percent.
    pub wage_share: u8,
    /// The future fee, in pounds, and whether the club he joins must pay it.
    pub option_fee: Option<i64>,
    pub mandatory: bool,
}

/// A move the game is to make on a later day.
#[derive(Debug, Clone)]
pub struct PendingMove {
    /// The offer's number, which names the move with the player's UID.
    pub number: u32,
    pub player: u32,
    pub from_club: Option<u32>,
    pub to_club: Option<u32>,
    pub day: FmDate,
    pub kind: PendingKind,
    /// Pounds; for a loan, pounds a month.
    pub fee: i64,
    pub clauses: TransferClauses,
    /// His wage and the last day of the contract he is to have, for a loan the loan's; none where the editor does not
    /// find that contract.
    pub wage: Option<i64>,
    pub expires: Option<i64>,
    pub loan: Option<PendingLoan>,
    /// Where the game keeps the move due, the offer, the contract and the player.
    due: u64,
    offer: u64,
    contract: Option<u64>,
    object: u64,
}

/// What to change of a move agreed: what is left out stays.
#[derive(Debug, Clone, Default)]
pub struct MoveChange {
    pub day: Option<FmDate>,
    pub fee: Option<i64>,
    pub wage: Option<i64>,
    /// The last day of the contract he is to have, or of the loan.
    pub expires: Option<i64>,
    pub clauses: Option<TransferClauses>,
}

/// A change to a move agreed, or its calling off, worked out from the game as it is now.
#[derive(Debug, Clone)]
pub struct PendingChange {
    pub before: PendingMove,
    /// The move as it will be; none once it is called off.
    pub after: Option<PendingMove>,
    patches: Vec<Patch>,
    /// For one called off, the writes that take it out of the list of those due.
    out_of_list: Vec<Patch>,
    /// What else the clubs agree, where that changes: the record is made as the change is written.
    clauses: Option<TransferClauses>,
}

impl PendingChange {
    /// Whether it is of the move agreed in the offer at `offer`.
    pub(crate) fn is_of(&self, offer: u64) -> bool {
        self.before.offer == offer
    }
}

/// A change written: what undoing it takes, until the game makes the move.
#[derive(Debug, Clone)]
pub struct PendingChanged {
    pub player: u32,
    pub number: u32,
    /// Whether it called the move off, and the move as it was.
    called_off: bool,
    before: PendingMove,
    patches: Vec<Patch>,
    blocks: Vec<u64>,
}

impl Session {
    /// Whether the editor finds the moves the game is to make on a later day.
    pub fn lists_pending_moves(&self) -> bool {
        self.layout.transfers.is_some()
    }

    /// The moves the game is to make on a later day, the soonest first.
    pub fn pending_moves(&self) -> Result<Vec<PendingMove>, MoveError> {
        let t = self.layout.transfers.as_ref().ok_or(MoveError::NoTransfers)?;
        let manager = self.transfer_manager(t)?;
        let offers = self.manager_list(manager + t.offers)?.elements(&self.process)?;
        let due = PointerList::read_or_empty(&self.process, manager + t.due)?.ok_or(MoveError::NoTransfers)?;
        let classes = self.offer_classes(t);
        let rows = self.competition_rows().unwrap_or_default();
        let mut moves: Vec<PendingMove> = due
            .elements(&self.process)?
            .into_iter()
            // One the game changes as it is read is left out rather than hide the others.
            .filter_map(|at| self.pending_move(t, classes, &rows, &offers, at).ok().flatten())
            .collect();
        moves.sort_by_key(|pending| (pending.day, pending.number));
        Ok(moves)
    }

    /// The move due at `due`; none where its offer is not agreed any more.
    fn pending_move(
        &self,
        t: &TransfersLayout,
        classes: &OfferClasses,
        rows: &CompetitionRows,
        offers: &[u64],
        due: u64,
    ) -> Result<Option<PendingMove>, MoveError> {
        let (process, layout) = (&self.process, &self.layout);
        let held = process.read_bytes(due, t.due_size as usize)?;
        let word =
            |bytes: &[u8], at: u64| u64::from_le_bytes(bytes[at as usize..at as usize + 8].try_into().expect("8"));
        let half =
            |bytes: &[u8], at: u64| u32::from_le_bytes(bytes[at as usize..at as usize + 4].try_into().expect("4"));
        let (person, number) = (word(&held, t.due_person), half(&held, t.due_number));
        let day = Kind::Date.decode(&held[t.due_day as usize..t.due_day as usize + 4]);
        let (Some(day), Some((offer, bytes))) =
            (FmDate::from_number(day), self.agreed_offer(t, offers, person, number)?)
        else {
            return Ok(None);
        };
        let object = person.wrapping_sub(layout.player.identity());
        let player = process.read_u32(object + layout.player.at(layout.player.uid, 0))?;
        let club_of = |team: u64| -> Option<u32> {
            let club = process.read_u64(team + layout.team.club).ok().filter(|&club| is_user_pointer(club))?;
            process.read_u32(club + layout.club.uid).ok()
        };
        let is_loan = classes.is_loan(word(&bytes, 0)) || bytes[t.offer_kind as usize] == LOAN_OFFER;
        let kind = match bytes[t.offer_kind as usize] {
            _ if is_loan => PendingKind::Loan,
            FREE_OFFER => PendingKind::EndOfContract,
            _ => PendingKind::Transfer,
        };
        let clauses = if is_loan {
            TransferClauses::default()
        } else {
            self.read_payment(t, word(&bytes, t.offer_payment), rows).unwrap_or_default()
        };
        let loan = match (&t.loan, is_loan) {
            (Some(l), true) => {
                let whole = process.read_bytes(offer, l.offer_size as usize)?;
                let fee = i64::from(half(&whole, l.offer_option_fee) as i32);
                let share = l.offer_share.first().map_or(0, |&at| half(&whole, at) & 0xFFFF);
                let option_fee = (fee >= 0).then_some(fee);
                let mandatory = option_fee.is_some() && whole[l.offer_fee_kind as usize] != OPTIONAL_FUTURE_FEE;
                Some(PendingLoan { wage_share: u8::try_from(share).unwrap_or(100), option_fee, mandatory })
            }
            _ => None,
        };
        let c = &layout.contract;
        let contract = self.waiting_contracts(t, object, number)?.into_iter().next().map(|(_, contract)| contract);
        let terms = contract.and_then(|contract| process.read_bytes(contract, c.end() as usize).ok());
        let term = |at: u64, kind: Kind| {
            terms.as_ref().map(|bytes| kind.decode(&bytes[at as usize..at as usize + 4])).filter(|&value| value > 0)
        };
        Ok(Some(PendingMove {
            number,
            player,
            // An offer for a player whose contract runs out names no club he leaves.
            from_club: club_of(word(&bytes, t.offer_seller)).or_else(|| self.leaves(object)),
            to_club: club_of(word(&bytes, t.offer_buyer)),
            day,
            kind,
            fee: i64::from(half(&bytes, t.offer_fee)),
            clauses,
            wage: term(c.wage, Kind::I32),
            expires: term(c.expires, Kind::Date),
            loan,
            due,
            offer,
            contract,
            object,
        }))
    }

    /// The entries of the record of the player `object`, one for each deal of his; none without a record.
    fn entries_of(&self, t: &TransfersLayout, object: u64) -> Result<Vec<u64>, MoveError> {
        let record = self.process.read_u64(object + self.layout.player.at(t.player_entries, 0))?;
        if !is_user_pointer(record) {
            return Ok(Vec::new());
        }
        let entries = PointerList::read_or_empty(&self.process, record)?;
        entries.map_or_else(|| Ok(Vec::new()), |entries| entries.elements(&self.process))
    }

    /// The offer `number` of the manager's `offers` with its bytes, while it is for the player whose person block is
    /// `person` and still agreed.
    fn agreed_offer(
        &self,
        t: &TransfersLayout,
        offers: &[u64],
        person: u64,
        number: u32,
    ) -> Result<Option<(u64, Vec<u8>)>, MoveError> {
        let Some(&offer) = offers.get(number as usize).filter(|&&offer| offer != 0) else {
            return Ok(None);
        };
        let bytes = self.process.read_bytes(offer, t.offer_size as usize)?;
        let holds = |at: u64, value: &[u8]| bytes[at as usize..].starts_with(value);
        let agreed = holds(t.offer_state, &[AGREED])
            && holds(t.offer_person, &person.to_le_bytes())
            && holds(t.offer_number, &number.to_le_bytes());
        Ok(agreed.then_some((offer, bytes)))
    }

    /// Whether the game is to move `player` on a later day, by a move of its own or one the editor arranged: one of
    /// those `pending_moves` lists.
    pub fn has_move_due(&self, player: &PlayerSummary) -> Result<bool, MoveError> {
        let t = self.layout.transfers.as_ref().ok_or(MoveError::NoTransfers)?;
        let (process, p) = (&self.process, &self.layout.player);
        let person = player.address + p.at(p.identity(), player.shift);
        let manager = self.transfer_manager(t)?;
        let due = PointerList::read_or_empty(process, manager + t.due)?.ok_or(MoveError::NoTransfers)?;
        let his = |at: &u64| process.read_u64(at + t.due_person).ok() == Some(person);
        for at in due.elements(process)?.into_iter().filter(his) {
            let offers = self.manager_list(manager + t.offers)?.elements(process)?;
            if self.agreed_offer(t, &offers, person, process.read_u32(at + t.due_number)?)?.is_some() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The contracts the player `object` is to have once the offer `number` is carried out, the first to begin first,
    /// each with the entry that holds it. A loan with a mandatory fee has two: the loan's, and the one he signs then.
    fn waiting_contracts(&self, t: &TransfersLayout, object: u64, number: u32) -> Result<Vec<(u64, u64)>, MoveError> {
        let mut found = Vec::new();
        for entry in self.entries_of(t, object)? {
            let held = self.process.read_bytes(entry, t.entry_size as usize)?;
            let at = t.entry_number as usize;
            let word = |at: usize| u64::from_le_bytes(held[at..at + 8].try_into().expect("8 bytes"));
            let contract = word(t.entry_contract as usize);
            if held[t.entry_state as usize] != WAITING
                || held[at..at + 4] != number.to_le_bytes()
                || !is_user_pointer(contract)
            {
                continue;
            }
            let signed = self.process.read_bytes(contract + self.layout.contract.signed, 4)?;
            found.push((Kind::Date.decode(&signed), entry, contract));
        }
        found.sort_unstable();
        Ok(found.into_iter().map(|(_, entry, contract)| (entry, contract)).collect())
    }

    /// The move of the player `uid` whose offer has the number `number`, while it waits for its day.
    fn find_pending(&self, uid: u32, number: u32) -> Result<PendingMove, MoveError> {
        self.pending_moves()?
            .into_iter()
            .find(|pending| pending.player == uid && pending.number == number)
            .ok_or(MoveError::NotPending)
    }

    /// Works out changing the move of the player `uid` agreed as the offer `number`. Of a loan the day, the monthly fee
    /// and the last day can change; of a free move at the end of a contract the day, the wage and the contract's end.
    /// Nothing is written.
    pub fn plan_pending_change(&self, uid: u32, number: u32, change: &MoveChange) -> Result<PendingChange, MoveError> {
        let t = self.transfers_layout()?;
        let before = self.find_pending(uid, number)?;
        let today = self.game_date().ok_or(MoveError::NoDate)?;
        let (process, layout) = (&self.process, &self.layout);
        let c = &layout.contract;
        let mut after = before.clone();
        let mut patches = Patches::default();
        let contract = before.contract.ok_or(MoveError::UnusualContract)?;
        let old = |at: u64| process.read_bytes(at, 4).map_err(MoveError::from);

        if let Some(day) = change.day.filter(|&day| day != before.day) {
            let (earliest, latest) = self.days_for(&before, today)?;
            if day.to_number() < earliest || (latest > 0 && day.to_number() > latest) {
                return Err(MoveError::MoveDay { earliest, latest });
            }
            let number = day.to_number();
            for at in [before.due + t.due_day, before.offer + t.offer_move_day] {
                patches.push(at, old(at)?, Kind::Date.encode(number, &[0; 4]));
            }
            // The contract starts on the day of the move, and so does the day he joined, where it is set.
            for at in [contract + c.signed, contract + c.joined] {
                let held = old(at)?;
                if Kind::Date.decode(&held) == before.day.to_number() {
                    let new = Kind::Date.encode(number, &held);
                    patches.push(at, held, new);
                }
            }
            after.day = day;
        }
        if let Some(fee) = change.fee.filter(|&fee| fee != before.fee) {
            if !(0..=MAX_FEE).contains(&fee) || before.kind == PendingKind::EndOfContract {
                return Err(MoveError::OutOfRange { field: "fee", value: fee, min: 0, max: MAX_FEE });
            }
            let pounds = u32::try_from(fee).expect("checked against MAX_FEE").to_le_bytes();
            let mut places = vec![before.offer + t.offer_fee];
            if before.kind == PendingKind::Loan {
                let l = t.loan.as_ref().ok_or(MoveError::NoTransfers)?;
                let terms = layout.loan.as_ref().and_then(|loan| loan.terms.as_ref()).ok_or(MoveError::NoTransfers)?;
                places.extend([
                    before.offer + l.offer_unused_fee,
                    contract + terms.monthly_fee,
                    contract + terms.unused_fee,
                ]);
            }
            for at in places {
                patches.push(at, old(at)?, pounds);
            }
            after.fee = fee;
        }
        if let Some(wage) = change.wage.filter(|&wage| Some(wage) != before.wage) {
            // A loan's wage is a part of the one he has.
            if before.kind == PendingKind::Loan {
                return Err(MoveError::OutOfRange { field: "contract.wage", value: wage, min: 0, max: 0 });
            }
            self.check_terms(MoveTerms { wage: Some(wage), expires: None }, None)?;
            let held = old(contract + c.wage)?;
            let new = Kind::I32.encode(wage, &held);
            patches.push(contract + c.wage, held, new);
            after.wage = Some(wage);
        }
        let bound = before.loan.is_some_and(|loan| loan.mandatory);
        let mut expires = change.expires.or(before.expires);
        if before.kind == PendingKind::Loan && (change.expires.is_some() || change.day.is_some()) {
            let (mut earliest, mut latest) = (after.day.plus_days(1).to_number(), self.own_end(&before)?);
            // One whose fee is mandatory ends with the season, whatever day it is given, and he signs for good on that
            // day: the contract he signs then starts on it, and ends after it.
            let signs = self.waiting_contracts(t, before.object, number)?.into_iter().nth(1).map(|(_, at)| at);
            if bound {
                let club = process.read_u64(process.read_u64(before.offer + t.offer_buyer)? + layout.team.club)?;
                let ends = self.bound_loan_end(club, after.day, latest);
                expires = change.expires.or(Some(ends));
                (earliest, latest) = (ends.max(earliest), ends.min(latest));
            }
            let within = expires.filter(|until| (earliest..=latest).contains(until));
            let Some(until) = within.and_then(FmDate::from_number) else {
                return Err(MoveError::LoanEnd { earliest, latest });
            };
            if let Some(signs) = signs.filter(|_| expires != before.expires) {
                let ends = Kind::Date.decode(&old(signs + c.expires)?);
                let dates = [
                    (c.signed, until.to_number()),
                    (c.joined, until.to_number()),
                    (c.expires, bought_until(until, ends)),
                ];
                for (offset, day) in dates {
                    let held = old(signs + offset)?;
                    let new = Kind::Date.encode(day, &held);
                    patches.push(signs + offset, held, new);
                }
            }
        } else if change.expires.is_some() || change.day.is_some() {
            self.check_terms(MoveTerms { wage: None, expires }, Some(after.day))?;
        }
        if let Some(ends) = expires.filter(|_| expires != before.expires) {
            let held = old(contract + c.expires)?;
            let new = Kind::Date.encode(ends, &held);
            patches.push(contract + c.expires, held, new);
            after.expires = expires;
        }
        let clauses = change.clauses.as_ref().filter(|clauses| !clauses.same_as(&before.clauses));
        let fits = |pending: &PendingMove| clauses_fit(&pending.clauses, pending.day, pending.wage.unwrap_or(0));
        if let Some(clauses) = clauses {
            if before.kind != PendingKind::Transfer {
                return Err(MoveError::ClauseLayout);
            }
            check_clauses(t, clauses, after.day, after.wage.unwrap_or(0))?;
            self.competitions_of(clauses)?;
            after.clauses = clauses.clone();
        } else if fits(&before).is_ok() {
            // What the clubs agreed goes by the day and the wage, which may be others now.
            fits(&after)?;
        }
        Ok(PendingChange {
            before,
            after: Some(after),
            patches: patches.0,
            out_of_list: Vec::new(),
            clauses: clauses.cloned(),
        })
    }

    /// Works out calling off the move of the player `uid` agreed as the offer `number` (see the module's notes). Nothing
    /// is written.
    pub fn plan_call_off(&self, uid: u32, number: u32) -> Result<PendingChange, MoveError> {
        let t = self.layout.transfers.as_ref().ok_or(MoveError::NoTransfers)?;
        let before = self.find_pending(uid, number)?;
        let today = self.game_date().ok_or(MoveError::NoDate)?;
        let mut patches = Patches::default();
        let bytes = self.process.read_bytes(before.offer, t.offer_size as usize)?;
        let entries_at = before.object + self.layout.player.at(t.player_entries, 0);
        self.call_off(t, before.offer, &bytes, entries_at, today, &mut patches)?;
        let manager = self.transfer_manager(t)?;
        let header = manager + t.due;
        let due = PointerList::read_or_empty(&self.process, header)?.ok_or(MoveError::NoTransfers)?;
        let elements = due.elements(&self.process)?;
        let place = elements.iter().position(|&at| at == before.due).ok_or(MoveError::NotPending)?;
        let mut out_of_list = Patches::default();
        removal_patches(&due, place, &elements, &mut out_of_list);
        if elements.len() == 1 {
            let flag = self.process.read_bytes(manager + t.due_flag, 1)?;
            out_of_list.push(manager + t.due_flag, flag, [0]);
        }
        Ok(PendingChange { before, after: None, patches: patches.0, out_of_list: out_of_list.0, clauses: None })
    }

    /// Writes a change to a move agreed, or its calling off. When a write fails, the ones before it are put back.
    pub fn apply_pending_change(&self, plan: &PendingChange) -> Result<PendingChanged, MoveError> {
        let t = self.transfers_layout()?;
        if let Some(lock) = self.structure_lock() {
            return Err(MoveError::Locked(lock));
        }
        let mut blocks = Vec::new();
        let mut patches = Patches(plan.patches.clone());
        let written = self.new_payment(t, plan, &mut patches, &mut blocks).and_then(|()| {
            let all: Vec<Patch> = patches.0.iter().chain(&plan.out_of_list).cloned().collect();
            self.apply_patches(&all)
        });
        if let Err(err) = written {
            self.give_back(&blocks);
            return Err(err);
        }
        Ok(PendingChanged {
            player: plan.before.player,
            number: plan.before.number,
            called_off: plan.after.is_none(),
            before: plan.before.clone(),
            patches: patches.0,
            blocks,
        })
    }

    /// Makes the payment record of a change to what else the clubs agree, and the write that links it to the offer. The
    /// old record stays as it was, for the undo.
    fn new_payment(
        &self,
        t: &TransfersLayout,
        plan: &PendingChange,
        patches: &mut Patches,
        blocks: &mut Vec<u64>,
    ) -> Result<(), MoveError> {
        let Some(clauses) = &plan.clauses else {
            return Ok(());
        };
        let at = plan.before.offer + t.offer_payment;
        let old = self.process.read_u64(at)?;
        // All of them: a bonus of the old record for one the clauses do not name must be told from one the editor cannot.
        let rows = self.competition_rows().unwrap_or_default();
        let new = self.make_payment(t, clauses, &rows, old, blocks)?;
        if !self.read_payment(t, new, &rows)?.same_as(clauses) {
            return Err(MoveError::NotApplied { address: at });
        }
        patches.push(at, old.to_le_bytes(), new.to_le_bytes());
        Ok(())
    }

    /// Takes a change to a move agreed back while the move waits for its day, provided the game still holds everything
    /// the change wrote; one called off waits again (see `bring_back`). Not to a day that is over.
    pub fn undo_pending_change(&self, done: &PendingChanged) -> Result<(), MoveError> {
        let (before, today) = (&done.before, self.game_date().ok_or(MoveError::NoDate)?);
        let over = MoveError::DayOver { day: before.day.to_number() };
        if done.called_off {
            return if before.day > today { self.bring_back(done) } else { Err(over) };
        }
        let now = self.find_pending(done.player, done.number)?;
        if (now.due, now.offer, now.contract) != (before.due, before.offer, before.contract) {
            return Err(MoveError::Changed { address: before.offer });
        }
        if now.day != before.day && before.day <= today {
            return Err(over);
        }
        self.undo_patches(&done.patches)?;
        self.give_back(&done.blocks);
        Ok(())
    }

    /// Has the move `done` called off wait for its day again: the offer and the entry as they were, provided the game
    /// still keeps both as the calling off left them, and the move at the end of the list of those due as it is now.
    /// Refused while another move is due for him, and once he has left the club that agreed it, but for a free move at
    /// the end of his contract with it.
    fn bring_back(&self, done: &PendingChanged) -> Result<(), MoveError> {
        let t = self.transfers_layout()?;
        let (process, before) = (&self.process, &done.before);
        let manager = self.transfer_manager(t)?;
        let person = before.object + self.layout.player.identity();
        if self.move_is_due(t, manager, person)? {
            return Err(MoveError::DealUnderWay);
        }
        let club = self.leaves(before.object);
        let ran_out = club.is_none() && before.kind == PendingKind::EndOfContract;
        if club != before.from_club && !ran_out {
            return Err(MoveError::LeftClub);
        }
        // The game lets go of a deal called off some time later: what it kept there may be another's by then.
        let offers = self.manager_list(manager + t.offers)?.elements(process)?;
        let listed = offers.get(done.number as usize) == Some(&before.offer)
            && process.read_u64(before.offer + t.offer_person)? == person
            && process.read_u64(before.due + t.due_person)? == person
            && process.read_u32(before.due + t.due_number)? == done.number;
        let entries = self.entries_of(t, before.object)?;
        let kept = |patch: &Patch| {
            let within = |at: u64, size: u64| (at..at + size).contains(&patch.address);
            within(before.offer, t.offer_size) || entries.iter().any(|&entry| within(entry, t.entry_size))
        };
        if !listed || !done.patches.iter().all(kept) {
            return Err(MoveError::Changed { address: before.offer });
        }
        let mut patches = Patches::default();
        for patch in done.patches.iter().rev() {
            patches.push(patch.address, patch.after.clone(), patch.before.clone());
        }
        let mut blocks = Vec::new();
        let due = [before.due.to_le_bytes()];
        let written = self.add_to_list(manager + t.due, &due, &mut patches, &mut blocks).and_then(|()| {
            let flag = process.read_bytes(manager + t.due_flag, 1)?;
            patches.push(manager + t.due_flag, flag, [1]);
            self.apply_patches(&patches.0)
        });
        if written.is_err() {
            self.give_back(&blocks);
        }
        written
    }

    /// The days the move can be on: after today, and while he is under contract with the club he leaves; for a free
    /// move at the end of his contract, once it has run out (no last day: 0).
    fn days_for(&self, pending: &PendingMove, today: FmDate) -> Result<(i64, i64), MoveError> {
        let next_day = today.plus_days(1).to_number();
        let ends = self.own_end(pending)?;
        Ok(match pending.kind {
            PendingKind::EndOfContract => {
                let free = FmDate::from_number(ends).map_or(next_day, |ends| ends.plus_days(1).to_number());
                (free.max(next_day), 0)
            }
            _ => (next_day, ends.max(next_day)),
        })
    }

    /// The club of the contract the player `object` has now; none for a free agent.
    fn leaves(&self, object: u64) -> Option<u32> {
        let p = &self.layout.player;
        let follow = |at: u64| self.process.read_u64(at).ok().filter(|&found| is_user_pointer(found));
        let club =
            follow(follow(follow(object + p.at(p.contract, 0))? + self.layout.contract.team)? + self.layout.team.club)?;
        self.process.read_u32(club + self.layout.club.uid).ok()
    }

    /// The last day of the contract he has now; 0 for none.
    fn own_end(&self, pending: &PendingMove) -> Result<i64, MoveError> {
        let p = &self.layout.player;
        let contract = self.process.read_u64(pending.object + p.at(p.contract, 0))?;
        if !is_user_pointer(contract) {
            return Ok(0);
        }
        Ok(Kind::Date.decode(&self.process.read_bytes(contract + self.layout.contract.expires, 4)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_contract_signed_after_a_loan_outlasts_it_by_a_season() {
        let until = |number| FmDate::from_number(number).expect("a day");
        assert_eq!(bought_until(until(20280629), 20300630), 20300630);
        // The loan moved on a season: to the day before that contract ends, or past it.
        assert_eq!(bought_until(until(20290629), 20290630), 20300630);
        assert_eq!(bought_until(until(20290629), 20280630), 20300630);
    }
}

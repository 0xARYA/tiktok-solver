//! Basic blocks of a bytecode function.

use std::collections::{BTreeMap, BTreeSet};

use crate::disassemble::Disassembly;
use crate::lift::registers;

use crate::decompile::graph::tries::Tries;
use crate::decompile::ir::{Expr, Stmt, Terminator};
use crate::decompile::translate::{self, Arguments, Translated, TryRegion};
use crate::error::{Error, Result};

/// Mark the key of a block that starts in the middle of an instruction:
/// where a protected region is left, and where a finalizer has ended.
const AFTER_LEAVE: u32 = 1 << 31;
const AFTER_FINALLY: u32 = 1 << 30;

const STRAY_JUMP: &str = "a jump goes to an address that is not an instruction of this function";
const UNUSUAL_REGION: &str =
    "a protected region is opened or left in a way the decompiler does not handle";
const RUNS_OFF_END: &str = "the function runs off its last instruction";

/// A function as blocks keyed by the address they start at.
pub struct Cfg {
    pub entry: u32,
    pub blocks: BTreeMap<u32, Block>,
}

impl Cfg {
    /// Fails, saying why, when the function has something blocks cannot express.
    pub fn build(arguments: &Arguments, disassembly: &Disassembly) -> Result<Self> {
        let entry = arguments.scope.function.entry;
        let translated = translate_all(arguments, disassembly)?;

        let starts: BTreeSet<u32> = translated.iter().map(|each| each.address).collect();
        let leaders = leaders(entry, &translated, &starts);
        if let Some(stray) = leaders.difference(&starts).next() {
            return Err(unsupported(*stray, STRAY_JUMP));
        }

        let mut builder = Builder {
            booleans: PreloadedBooleans::of(&translated),
            starts,
            leaders,
            blocks: BTreeMap::new(),
            open: None,
        };
        for instruction in translated {
            builder.add(instruction)?;
        }

        Ok(Self {
            entry,
            blocks: builder.blocks,
        })
    }

    /// Where control can go from a block, also when an exception or a `return` abandons it.
    pub fn successors(&self, block: u32, tries: &Tries) -> Vec<u32> {
        let mut successors = self.blocks[&block].terminator.successors();
        successors.extend(tries.abandoned_to(block));
        successors
    }

    /// Entries of the functions made by a block that can run again within one call.
    pub fn closures_made_in_cycles(&self, tries: &Tries) -> BTreeSet<u32> {
        self.blocks
            .iter()
            .filter(|(address, _)| self.is_in_cycle(**address, tries))
            .flat_map(|(_, block)| block.closures())
            .collect()
    }

    fn is_in_cycle(&self, start: u32, tries: &Tries) -> bool {
        let mut seen = BTreeSet::new();
        let mut pending = self.successors(start, tries);

        while let Some(block) = pending.pop() {
            if block == start {
                return true;
            }
            if self.blocks.contains_key(&block) && seen.insert(block) {
                pending.extend(self.successors(block, tries));
            }
        }
        false
    }
}

/// Statements that run one after the other. Its items are the statements and, one past the last
/// of them, the terminator.
pub struct Block {
    pub statements: Vec<Stmt>,
    pub terminator: Terminator,
}

impl Block {
    /// The registers the item reads, once per read.
    pub fn reads(&self, item: usize) -> Vec<u32> {
        match self.statements.get(item) {
            Some(statement) => statement.used(),
            None => self.terminator.used(),
        }
    }

    /// The registers the item changes in place, as `r++` does.
    pub fn updates(&self, item: usize) -> BTreeSet<u32> {
        match self.statements.get(item) {
            Some(statement) => statement.updated(),
            None => self.terminator.updated(),
        }
    }

    /// The registers the item assigns or changes in place.
    pub fn writes(&self, item: usize) -> BTreeSet<u32> {
        match self.statements.get(item) {
            Some(statement) => statement.written(),
            None => self.terminator.updated(),
        }
    }

    /// The register the item assigns.
    pub fn defines(&self, item: usize) -> Option<u32> {
        self.statements.get(item)?.defined()
    }

    /// The expressions the item evaluates, in order.
    pub fn expressions_mut(&mut self, item: usize) -> Vec<&mut Expr> {
        match self.statements.get_mut(item) {
            Some(statement) => statement.expressions_mut(),
            None => self.terminator.expression_mut().into_iter().collect(),
        }
    }

    fn closures(&self) -> impl Iterator<Item = u32> {
        self.statements
            .iter()
            .flat_map(Stmt::expressions)
            .chain(self.terminator.expression())
            .flat_map(Expr::subtree)
            .filter_map(|expression| match expression {
                Expr::Closure(entry) => Some(*entry),
                _ => None,
            })
    }
}

fn unsupported(address: u32, reason: &str) -> Error {
    Error::Code {
        address,
        reason: reason.to_string(),
    }
}

/// Every instruction of the function, in address order.
fn translate_all(arguments: &Arguments, disassembly: &Disassembly) -> Result<Vec<Translated>> {
    let function = arguments.scope.function;
    function
        .instructions
        .iter()
        .map(|address| {
            translate::instruction(arguments, &disassembly.instructions[address])
                .map_err(|reason| unsupported(*address, &reason))
        })
        .collect()
}

/// Addresses a block must start at: the entry, every jump target, every handler,
/// and whatever follows a transfer.
fn leaders(entry: u32, translated: &[Translated], starts: &BTreeSet<u32>) -> BTreeSet<u32> {
    let mut leaders = BTreeSet::from([entry]);
    let mut targets = BTreeSet::new();

    for instruction in translated {
        if let Some(terminator) = &instruction.terminator {
            targets.extend(terminator.successors());
            leaders.insert(instruction.end);
        }
        if instruction.try_region.is_some() {
            targets.extend(loaded_numbers(instruction));
            leaders.insert(instruction.end);
        }
    }

    // The address after the last transfer need not hold an instruction of this function.
    leaders.retain(|leader| starts.contains(leader));
    leaders.extend(targets);
    leaders
}

/// Numbers an instruction loads, any of which could be the handler address its `TRY` uses.
fn loaded_numbers(instruction: &Translated) -> impl Iterator<Item = u32> {
    instruction
        .statements
        .iter()
        .filter_map(|statement| match statement {
            Stmt::Assign {
                value: Expr::Literal(number),
                ..
            } => number.parse().ok(),
            _ => None,
        })
}

/// Which of the preloaded `true` and `false` registers still hold those values throughout.
struct PreloadedBooleans {
    reassigned: BTreeSet<u32>,
}

impl PreloadedBooleans {
    fn of(translated: &[Translated]) -> Self {
        let reassigned = translated
            .iter()
            .flat_map(|instruction| &instruction.statements)
            .filter_map(Stmt::defined)
            .collect();
        Self { reassigned }
    }

    /// The boolean an expression is known to be: a literal, or an untouched preloaded register.
    fn value(&self, expression: &Expr) -> Option<bool> {
        match expression {
            Expr::Literal(text) => text.parse().ok(),
            Expr::Register(register) if !self.reassigned.contains(register) => match *register {
                registers::TRUE => Some(true),
                registers::FALSE => Some(false),
                _ => None,
            },
            _ => None,
        }
    }
}

struct Builder {
    booleans: PreloadedBooleans,
    /// Addresses of the function's instructions.
    starts: BTreeSet<u32>,
    /// The ones a block must start at.
    leaders: BTreeSet<u32>,
    blocks: BTreeMap<u32, Block>,
    /// The block being filled.
    open: Option<OpenBlock>,
}

struct OpenBlock {
    start: u32,
    statements: Vec<Stmt>,
}

impl Builder {
    /// Appends one instruction, and ends its block at a transfer or where the next instruction is
    /// a jump target.
    fn add(&mut self, instruction: Translated) -> Result<()> {
        let address = instruction.address;
        let end = instruction.end;

        let mut statements = instruction.statements;
        if let Some(before) = instruction.end_finally {
            let after_finalizer = statements.split_off(before);
            self.add_statements(address, statements)?;

            let next = address | AFTER_FINALLY;
            self.close(Terminator::EndFinally { next });
            self.open_block(next);
            statements = after_finalizer;
        }
        self.add_statements(address, statements)?;

        let transfer = match instruction.try_region {
            Some(region) => {
                let opened = self.open_region(region, end);
                Some(opened.ok_or_else(|| unsupported(address, UNUSUAL_REGION))?)
            }
            None => instruction.terminator,
        };
        match transfer {
            Some(terminator) => self.close(terminator),
            None if self.leaders.contains(&end) => self.close(Terminator::Jump(end)),
            None if self.starts.contains(&end) => {}
            None => return Err(unsupported(address, RUNS_OFF_END)),
        }
        Ok(())
    }

    /// Appends an instruction's statements. Leaving a protected region starts a new block,
    /// so that the region is a set of whole blocks.
    fn add_statements(&mut self, address: u32, statements: Vec<Stmt>) -> Result<()> {
        // An instruction without statements can still be what a block starts at.
        self.open_block(address);

        for (position, statement) in statements.into_iter().enumerate() {
            let open = self.open_block(address);
            let is_first_of_block = open.start == address && open.statements.is_empty();

            if statement == Stmt::LeaveTry && !is_first_of_block {
                let key = if position == 0 && open.start != address {
                    address
                } else {
                    address | AFTER_LEAVE
                };
                if open.start == key || self.blocks.contains_key(&key) {
                    return Err(unsupported(address, UNUSUAL_REGION));
                }

                self.close(Terminator::Jump(key));
                self.open_block(key);
            }
            self.open_block(address).statements.push(statement);
        }
        Ok(())
    }

    /// The block being filled, which starts at `start` when there is none yet.
    fn open_block(&mut self, start: u32) -> &mut OpenBlock {
        self.open.get_or_insert_with(|| OpenBlock {
            start,
            statements: Vec::new(),
        })
    }

    fn close(&mut self, terminator: Terminator) {
        let open = self.open.take().expect("an instruction opens a block");
        let block = Block {
            statements: open.statements,
            terminator,
        };
        self.blocks.insert(open.start, block);
    }

    fn open_region(&self, region: TryRegion, body: u32) -> Option<Terminator> {
        Some(Terminator::Try {
            body,
            handler: self.handler_address(region.handler)?,
            finally: self.booleans.value(&region.finally)?,
        })
    }

    /// The handler address the open block last put in `register`.
    fn handler_address(&self, register: u32) -> Option<u32> {
        let statements = &self.open.as_ref()?.statements;
        let loaded = statements
            .iter()
            .rfind(|statement| statement.defined() == Some(register))?;
        match loaded {
            Stmt::Assign {
                value: Expr::Literal(address),
                ..
            } => address.parse().ok(),
            _ => None,
        }
    }
}

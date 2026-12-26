//! Takes apart TikTok's web scripts, whose program runs on a register virtual machine.
//!
//! Each module is one step, and uses only those before it:
//!
//! 1. `syntax`: parsing and editing JavaScript
//! 2. `deobfuscate`: the script without its indirections
//! 3. `extract`: the virtual machine's bytecode, constants and handlers
//! 4. `lift`: what each handler does, as primitive operations
//! 5. `disassemble`: the bytecode as instructions, and their listing
//! 6. `decompile`: the instructions as JavaScript

mod decompile;
mod deobfuscate;
mod disassemble;
mod error;
mod extract;
mod lift;
mod syntax;

pub use deobfuscate::deobfuscate;
pub use error::{Error, Result};
pub use syntax::Script;

use disassemble::Disassembly;
use lift::Machine;

/// The virtual machine program of a script, taken apart.
pub struct Program {
    machine: Machine,
    disassembly: Disassembly,
}

impl Program {
    pub fn read(script: &str) -> Result<Self> {
        let script = deobfuscate(script)?;
        let machine = lift::lift(extract::extract(&script)?);
        let disassembly = disassemble::disassemble(&machine);

        Ok(Self {
            machine,
            disassembly,
        })
    }

    /// How much was decoded, and where decoding had to stop.
    pub fn summary(&self) -> String {
        let mut summary = self.disassembly.summary();

        for (address, failure) in &self.disassembly.failures {
            summary += &format!("\nstopped at {address:06x}: {failure}");
        }

        summary
    }

    /// Every instruction, in address order.
    pub fn disassemble(&self) -> String {
        disassemble::listing(&self.machine, &self.disassembly)
    }

    /// The program as JavaScript functions.
    pub fn decompile(&self) -> Result<String> {
        decompile::decompile(&self.machine, &self.disassembly)
    }
}

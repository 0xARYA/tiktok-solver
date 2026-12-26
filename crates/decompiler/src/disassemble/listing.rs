use std::collections::BTreeSet;

use crate::lift::{Machine, Mnemonic, Operation};

use crate::disassemble::instruction::Instruction;
use crate::disassemble::render::{Renderer, native_label};
use crate::disassemble::walk::{Disassembly, function_label};

/// Where operations start: two spaces, a six-digit address, two spaces.
const OPERATION_COLUMN: usize = 10;

/// The whole disassembly as text: every instruction in address order, then the native handlers.
pub fn write(machine: &Machine, disassembly: &Disassembly) -> String {
    let mut renderer = Renderer::new(machine, disassembly);
    let mut listing = String::new();
    let mut natives = BTreeSet::new();
    let mut expected = 0;

    for instruction in disassembly.instructions.values() {
        let address = instruction.address;
        listing += &not_reached(expected, address);
        expected = expected.max(instruction.end());

        let native = native_opcode(machine, instruction);
        natives.extend(native);

        let label = disassembly.label(address);
        match (renderer.arrive(address), native) {
            (Some(header), Some(opcode)) => {
                listing += &format!("{label}: {}    {header}\n", native_label(opcode));
                continue;
            }
            (Some(header), None) => listing += &format!("\n{label}:    {header}\n"),
            (None, _) if renderer.is_target(address) => listing += &format!("{label}:\n"),
            (None, _) => {}
        }

        listing += &instruction_lines(&mut renderer, instruction);
    }

    listing += &not_reached(expected, disassembly.bytecode_bytes);
    listing + &native_handlers(machine, disassembly, &natives)
}

fn not_reached(from: u32, to: u32) -> String {
    if to <= from {
        return String::new();
    }

    let skipped = to - from;
    format!("\n; {skipped} bytes not reached: {from:06x}..{to:06x}\n")
}

/// The opcode, when the instruction runs a handler that is a whole JavaScript function.
fn native_opcode(machine: &Machine, instruction: &Instruction) -> Option<u16> {
    instruction
        .operations(machine)
        .iter()
        .any(|operation| operation.mnemonic == Mnemonic::Native)
        .then_some(instruction.opcode)
}

/// The address, then one line per operation. Nothing, when the instruction shows no operation.
fn instruction_lines(renderer: &mut Renderer, instruction: &Instruction) -> String {
    let continuation = format!("\n{}", " ".repeat(OPERATION_COLUMN));
    let operations: Vec<String> = renderer
        .instruction(instruction)
        .iter()
        .map(|line| line.replace('\n', &continuation))
        .collect();
    if operations.is_empty() {
        return String::new();
    }

    let operations = operations.join(&continuation);
    format!("  {:06x}  {operations}\n", instruction.address)
}

/// Handlers that are whole JavaScript functions, printed once each, under the functions they are.
fn native_handlers(
    machine: &Machine,
    disassembly: &Disassembly,
    natives: &BTreeSet<u16>,
) -> String {
    let mut section =
        String::from("\n; native handlers: JavaScript functions stored in the handler table\n");

    for opcode in natives {
        let label = native_label(*opcode);
        let functions = native_functions(machine, disassembly, *opcode).join(", ");
        section += &format!("\n{label}:    ; {functions}\n");

        let operations = &machine.handlers[*opcode as usize].operations;
        for line in operations
            .iter()
            .filter_map(Operation::source)
            .flat_map(str::lines)
        {
            section += &format!("    {}\n", with_function_labels(line, disassembly));
        }
    }

    section
}

/// The functions whose whole body is this native handler.
fn native_functions(machine: &Machine, disassembly: &Disassembly, opcode: u16) -> Vec<String> {
    let is_native = |entry: &u32| {
        disassembly
            .instructions
            .get(entry)
            .and_then(|instruction| native_opcode(machine, instruction))
            == Some(opcode)
    };
    disassembly
        .functions
        .keys()
        .filter(|entry| is_native(entry))
        .map(|entry| function_label(*entry))
        .collect()
}

/// `enter(1234, ...` and `closure(1234, ...` name a function by its entry address in decimal;
/// the listing shows the label instead.
fn with_function_labels(line: &str, disassembly: &Disassembly) -> String {
    let mut labeled = String::with_capacity(line.len());
    let mut rest = line;

    while let Some((found, call)) = ["enter(", "closure("]
        .iter()
        .filter_map(|call| rest.find(call).map(|found| (found, *call)))
        .min()
    {
        let (before, after) = rest.split_at(found + call.len());
        let digits = after.len() - after.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let (entry, after) = after.split_at(digits);
        labeled += before;
        labeled += &match entry.parse() {
            Ok(entry) if disassembly.functions.contains_key(&entry) => function_label(entry),
            _ => entry.to_string(),
        };
        rest = after;
    }
    labeled + rest
}

use std::error::Error;
use std::process::ExitCode;

use decompiler::Program;

const USAGE: &str = "usage: cli <command>, which prints its result

  disassemble <script>  the virtual machine program as a listing
  decompile <script>    the program as JavaScript functions";

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();

    match run(&arguments) {
        Ok(output) => {
            print!("{output}");
            ExitCode::SUCCESS
        }

        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(arguments: &[&str]) -> Result<String> {
    match *arguments {
        ["disassemble", script] => Ok(read(script)?.disassemble()),
        ["decompile", script] => Ok(read(script)?.decompile()?),
        _ => Err(USAGE.into()),
    }
}

fn read(path: &str) -> Result<Program> {
    let script = std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
    let program = Program::read(&script)?;
    eprintln!("{}", program.summary());

    Ok(program)
}

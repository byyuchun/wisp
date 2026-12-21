use std::io::{self, BufRead, Write};

use wisp::eval::Interpreter;

fn main() {
    let mut interpreter = Interpreter::default();
    println!("wisp 0.1 — a tiny Lisp. Type :help for help, :quit to exit.");
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    loop {
        print!("wisp> ");
        stdout.flush().expect("flush prompt");
        let mut input = String::new();
        if stdin.lock().read_line(&mut input).unwrap_or(0) == 0 {
            break;
        }
        let input = input.trim();
        match input {
            ":quit" | ":q" => break,
            ":help" => println!("Enter Wisp expressions. Commands: :help, :quit"),
            "" => {}
            source => {
                let result = interpreter.run(source);
                for line in result.output {
                    println!("{line}");
                }
                if let Some(error) = result.error {
                    eprintln!("error: {error}");
                } else if let Some(value) = result.value {
                    println!("{value}");
                }
            }
        }
    }
}

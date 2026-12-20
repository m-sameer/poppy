use std::env;
use std::fs::File;
use std::io::{self, BufRead, BufReader, BufWriter};
use std::process;

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() != 3 {
        eprintln!("Usage: {} <input.tsv> <output.fst>", args[0]);
        eprintln!("Input TSV must have UTF-8 keys and u64 values separated by TAB, sorted by UTF-8 bytes.");
        process::exit(2);
    }
    let input_path = &args[1];
    let output_path = &args[2];

    if let Err(err) = build_fst(input_path, output_path) {
        eprintln!("Error building FST: {err}");
        process::exit(1);
    }
}

fn build_fst(input_path: &str, output_path: &str) -> Result<(), Box<dyn std::error::Error>> {
    let infile = File::open(input_path)?;
    let reader = BufReader::with_capacity(1 << 20, infile);

    let outfile = File::create(output_path)?;
    let writer = BufWriter::with_capacity(1 << 20, outfile);
    let mut builder = fst::MapBuilder::new(writer)?;

    let mut count: u64 = 0;
    for (line_no, line_res) in reader.lines().enumerate() {
        let line = line_res?;
        if line.is_empty() {
            continue;
        }
        let (key, val_str) = line.rsplit_once('\t').ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("Line {} missing TAB separator", line_no + 1),
            )
        })?;
        let val: u64 = val_str.parse().map_err(|e| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("Line {} invalid u64 '{}': {}", line_no + 1, val_str, e),
            )
        })?;
        builder.insert(key.as_bytes(), val)?;
        count += 1;
    }

    builder.finish()?;
    eprintln!("Built {} ({} entries)", output_path, count);
    Ok(())
}

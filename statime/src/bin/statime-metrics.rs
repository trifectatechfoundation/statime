#![forbid(unsafe_code)]
#![allow(missing_docs)]

fn main() -> Result<(), Box<dyn std::error::Error>> {
    statime::metrics_exporter_main()
}

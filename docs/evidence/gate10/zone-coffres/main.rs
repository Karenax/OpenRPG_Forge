fn main() -> Result<(), Box<dyn std::error::Error>> {
    forge_runtime::module_game::run(std::env::args_os().skip(1))
}

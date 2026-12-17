# Writes the inputs of the consumed intent for circuits/crates/intent_logic and for noir/intent_logic_al.
#   elixir <this file> <experiments/al> <output directory>
[dir, out] = System.argv()
Code.require_file(Path.join(dir, "elixir/poseidon2.ex"))
Code.require_file(Path.join(dir, "elixir/fixture.ex"))
alias AnomaLocal.Fixture
instance = Fixture.instance()
File.mkdir_p!(out)
File.write!(Path.join(out, "intent_logic.toml"), Fixture.prover_toml(instance))
File.write!(Path.join(out, "intent_logic_al.toml"), Fixture.checker_toml(instance))

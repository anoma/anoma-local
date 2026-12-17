# Runs al/intent_logic.al in AL-Ex on the test cases of circuits/crates/intent_logic. Run it from an AL-Ex checkout:
#   mix run <this file> <experiments/al> <AL source relative to it>
[dir, source] = System.argv()
Code.require_file(Path.join(dir, "elixir/poseidon2.ex"))
Code.require_file(Path.join(dir, "elixir/fixture.ex"))

defmodule AnomaLocal.AlText do
  def term(true), do: "true"
  def term(false), do: "false"
  def term(n) when is_integer(n), do: Integer.to_string(n)
  def term(list) when is_list(list), do: "[" <> Enum.map_join(list, ", ", &term/1) <> "]"

  def term(map) when is_map(map),
    do: "#\{" <> Enum.map_join(Enum.sort(map), ", ", fn {k, v} -> "#{k} => #{term(v)}" end) <> "}"

  def objects(i) do
    """
    new resource #{term(i.intent)} Intent,
    new terms #{term(i.terms)} Terms,
    new resource #{term(i.created)} Created,
    new action_tree_path #{term(i.created_path)} Path,
    new intent_witness \#{intent => Intent, nullifier_key => #{i.nullifier_key}, terms => Terms, created => Created, created_path => Path} Witness,
    new logic_instance \#{tag => #{i.tag}, is_consumed => #{term(i.is_consumed)}, action_tree_root => #{i.action_tree_root}, app_data_hash => #{i.app_data_hash}} Instance
    """
  end

  def check(i), do: objects(i) <> ",\nintent_logic Instance Witness."
end

alias AnomaLocal.{AlText, Fixture}

version = Mix.Project.config()[:version]
{:ok, _} = AL.Native.register(:list, :poseidon2, AnomaLocal.Poseidon2, :hash, 1)
%AL{result: {:atomic, _}} = AL.run(File.read!(Path.join(dir, source)))

accepted? = fn instance, opts ->
  case AL.run(AlText.check(instance), opts) do
    %AL{result: {:atomic, _}} = al -> {true, al}
    %AL{result: {:aborted, _}} = al -> {false, al}
  end
end

filled = Fixture.instance()
other_action = Fixture.root([filled.tag, Fixture.commitment(%{filled.created | nonce: 5})])
put = fn instance, key, field, value -> Map.update!(instance, key, &Map.put(&1, field, value)) end

cases = [
  {"accepts the created resource of the terms", true, filled},
  {"accepts any witness when the intent is not consumed", true, %{filled | is_consumed: false, tag: 1}},
  {"rejects a quantity above the terms", false, put.(filled, :created, :quantity, 5)},
  {"rejects another value", false, put.(filled, :created, :value_ref, 11)},
  {"rejects an ephemeral created resource", false, put.(filled, :created, :is_ephemeral, true)},
  {"rejects another random seed", false, put.(filled, :created, :rand_seed, 6)},
  {"rejects terms that are not the label", false,
   filled |> put.(:terms, :want_quantity, 3) |> put.(:created, :quantity, 3)},
  {"rejects a resource of another action", false, %{filled | action_tree_root: other_action}},
  {"rejects a tag that is not the nullifier", false, %{filled | tag: filled.tag + 1}},
  {"rejects another nullifier key", false, %{filled | nullifier_key: 41}},
  {"rejects a path index past the leaves", false, put.(filled, :created_path, :index, 10)},
  {"rejects an intent quantity of 2", false, put.(filled, :intent, :quantity, 2)}
]

IO.puts("AL-Ex #{version}")

failures =
  Enum.count(cases, fn {name, expected, instance} ->
    {actual, _} = accepted?.(instance, [])
    IO.puts("#{if actual == expected, do: "ok  ", else: "FAIL"} #{name}")
    actual != expected
  end)

%AL{result: {:atomic, {bindings, _, _}}} =
  AL.run(AlText.objects(filled) <> ",\nnullifier Intent #{filled.nullifier_key} Tag, commitment Created Commitment.")

IO.puts(
  "forward mode: the relation computes the tag #{if bindings["$Tag"] == filled.tag, do: "equal to", else: "NOT equal to"} " <>
    "the fixture, and the commitment #{if bindings["$Commitment"] == Fixture.commitment(filled.created), do: "equal to", else: "NOT equal to"} the fixture"
)

times =
  for _ <- 1..30 do
    {us, {true, _}} = :timer.tc(fn -> accepted?.(filled, []) end)
    us
  end
  |> Enum.sort()

IO.puts("check of the consumed intent: median #{Enum.at(times, 15) / 1000} ms, min #{hd(times) / 1000} ms over 30 runs")

{true, %AL{result: {:atomic, {_, _, traced}}}} = accepted?.(filled, trace: [:domino])
tree = AL.Trace.derivation_tree(traced)
rendered = ExUnit.CaptureIO.capture_io(fn -> AL.Trace.render_tree(tree) end)
logic = rendered |> String.split(":intent_logic(", parts: 2) |> List.last()
calls = Regex.scan(~r/<- :([a-z_0-9]+)\(/, logic) |> Enum.map(fn [_, name] -> name end) |> Enum.frequencies()
IO.puts("derivation tree of intent_logic: #{inspect(Enum.sort(calls))}")
IO.puts("poseidon2 calls in the tree: #{Map.get(calls, "poseidon2", 0)}, the relation makes 11")
File.write!(Path.join(System.tmp_dir!(), "intent_logic_derivation_#{version}.txt"), rendered)

System.halt(if failures == 0, do: 0, else: 1)

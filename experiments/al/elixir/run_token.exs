# Runs al/token.al in AL-Ex on the test cases of circuits/crates/token_logic, with its test keys and signatures, and on
# the selection and the balance check of crates/wallet. Run it from an AL-Ex 0.6.1 checkout:
#   mix run <this file> <experiments/al>
[dir] = System.argv()
for file <- ~w(poseidon2 fixture p256), do: Code.require_file(Path.join(dir, "elixir/#{file}.ex"))
Code.require_file(Path.join(dir, "elixir/al_text.ex"))

alias AnomaLocal.{AlText, Fixture}

noir = File.read!(Path.join(dir, "../../circuits/crates/token_logic/src/main.nr"))
bytes = fn text -> Regex.scan(~r/0x([0-9a-f]{2})/, text) |> Enum.map(fn [_, b] -> String.to_integer(b, 16) end) end
integer = fn list -> list |> :binary.list_to_bin() |> :binary.decode_unsigned() end

key = fn name ->
  [_, x, y] = Regex.run(~r/global #{name}: PublicKey = PublicKey \{\s*x: \[(.*?)\],\s*y: \[(.*?)\],/s, noir)
  %{x: integer.(bytes.(x)), y: integer.(bytes.(y))}
end

signature = fn name ->
  [_, list] = Regex.run(~r/global #{name}: \[u8; 64\] = \[(.*?)\];/s, noir)
  {r, s} = bytes.(list) |> Enum.split(32)
  [integer.(r), integer.(s)]
end

owner = key.("OWNER")
issuer = key.("ISSUER")
mask = Bitwise.bsl(1, 128) - 1
key_hash = fn k -> Fixture.hash(:public_key, [Bitwise.bsr(k.x, 128), Bitwise.band(k.x, mask), Bitwise.bsr(k.y, 128), Bitwise.band(k.y, mask)]) end
order = 0xFFFFFFFF00000000FFFFFFFFFFFFFFFFBCE6FAADA7179E84F3B9CAC2FC632551
root = 77

owned = %{
  logic_ref: 1,
  label_ref: key_hash.(issuer),
  value_ref: key_hash.(owner),
  quantity: 5,
  nonce: 2,
  nullifier_key_commitment: Fixture.hash(:nullifier_key, [42]),
  is_ephemeral: false,
  rand_seed: 3
}

ephemeral = %{owned | is_ephemeral: true}

check = fn token, signer, sig, opts ->
  tag = Keyword.get(opts, :tag, Fixture.nullifier(token, 42))

  text = """
  new resource #{AlText.term(token)} Token,
  new public_key #{AlText.term(signer)} Signer,
  new token_witness \#{token => Token, nullifier_key => 42, signer => Signer, signature => #{AlText.term(sig)}} Witness,
  new logic_instance \#{tag => #{tag}, is_consumed => true, action_tree_root => #{Keyword.get(opts, :root, root)}, app_data_hash => 0} Instance,
  token_logic Instance Witness.
  """

  match?(%AL{result: {:atomic, _}}, AL.run(text))
end

{:ok, _} = AL.Native.register(:list, :poseidon2, AnomaLocal.Poseidon2, :hash, 1)
{:ok, _} = AL.Native.register(:list, :p256_verify, AnomaLocal.P256, :verify, 1)

for file <- ~w(intent_logic token) do
  %AL{result: {:atomic, _}} = AL.run(File.read!(Path.join(dir, "al/#{file}.al")))
end

[owner_r, owner_s] = signature.("OWNER_SIGNATURE")
zero_key = %{x: 0, y: 0}

logic_cases = [
  {"accepts a signature of the owner", true, check.(owned, owner, [owner_r, owner_s], [])},
  {"accepts a signature of the issuer on an ephemeral token", true,
   check.(ephemeral, issuer, signature.("ISSUER_SIGNATURE"), [])},
  {"accepts a token of quantity 0 without a signature", true,
   check.(%{ephemeral | quantity: 0}, zero_key, [0, 0], [])},
  {"rejects a persistent token that its issuer signs", false,
   check.(owned, issuer, signature.("ISSUER_SIGNATURE"), [])},
  {"rejects an ephemeral token that its owner signs", false, check.(ephemeral, owner, [owner_r, owner_s], [])},
  {"rejects a signature over another action tree root", false,
   check.(owned, owner, [owner_r, owner_s], root: root + 1)},
  {"rejects a tag of another token", false,
   check.(owned, owner, [owner_r, owner_s], tag: Fixture.nullifier(%{owned | nonce: 3}, 42))},
  {"rejects the high s of a valid signature", false, check.(owned, owner, [owner_r, order - owner_s], [])}
]

IO.puts("AL-Ex #{Mix.Project.config()[:version]}")
IO.puts("high s passes the P-256 native alone: #{AnomaLocal.P256.verify([owner.x, owner.y, owner_r, order - owner_s, root])}")

%AL{result: {:atomic, {bindings, _, _}}} = AL.run("new public_key #{AlText.term(owner)} Owner, key_hash Owner Hash.")
rust = 0x16C77995E1A58F0BECE092EBA36EFA37D5639B78B99C28828F29BA4E0B09EF00
logic_cases = logic_cases ++ [{"computes the key hash of the Rust crate", true, bindings["$Hash"] == rust}]

resource = fn label, quantity -> %{owned | label_ref: label, quantity: quantity, nonce: quantity} end
candidates = [resource.(100, 3), resource.(100, 7), resource.(200, 50), resource.(100, 2), resource.(100, 5)]

objects =
  candidates
  |> Enum.with_index()
  |> Enum.map_join(",\n", fn {r, i} -> "new resource #{AlText.term(r)} R#{i}" end)

list = "[" <> Enum.map_join(0..(length(candidates) - 1), ", ", &"R#{&1}") <> "]"
quantities = fn resources -> Enum.map(resources, & &1.quantity) end

%AL{result: {:atomic, {b, _, _}}} = AL.run(objects <> ",\nselect #{list} [1, 100] 9 Selected Change.")
%AL{result: {:atomic, {all, _, _}}} =
  AL.run(objects <> ",\nfindall Selected Exact {select #{list} [1, 100] 10 Selected 0}.")

%AL{result: {:atomic, _}} = AL.run(objects <> ",\nbalances [R1, R4] [R1, R0] 2.")
%AL{result: unbalanced} = AL.run(objects <> ",\nbalances [R1, R4] [R1, R0] 1.")

application_cases = [
  {"selects largest first, as crates/wallet: 7 and 5 for 9, change 3", true,
   quantities.(b["$Selected"]) == [7, 5] and b["$Change"] == 3},
  {"finds every selection without change for 10: 7 3, and 5 3 2", true,
   Enum.map(all["$Exact"], quantities) == [[7, 3], [5, 3, 2]]},
  {"accepts spends of 7 and 5 for outputs of 7 and 3 and a fee of 2", true, true},
  {"rejects the same with a fee of 1", true, match?({:aborted, _}, unbalanced)}
]

failures =
  Enum.count(logic_cases ++ application_cases, fn {name, expected, actual} ->
    IO.puts("#{if actual == expected, do: "ok  ", else: "FAIL"} #{name}")
    actual != expected
  end)

times =
  for _ <- 1..30 do
    {us, true} = :timer.tc(fn -> check.(owned, owner, [owner_r, owner_s], []) end)
    us
  end
  |> Enum.sort()

IO.puts("check of a consumed token: median #{Enum.at(times, 15) / 1000} ms over 30 runs")
System.halt(if failures == 0, do: 0, else: 1)

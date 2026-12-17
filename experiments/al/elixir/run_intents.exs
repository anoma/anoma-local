# Runs the example intents of al/intents.al in AL-Ex: a limit order with partial fills, a sealed-bid auction (check a
# winner, and search for it with the same relation) and a credential-gated order. Run it from an AL-Ex 0.6.1 checkout:
#   mix run <this file> <experiments/al>
[dir] = System.argv()
Code.require_file(Path.join(dir, "elixir/al_text.ex"))
alias AnomaLocal.AlText

%AL{result: {:atomic, _}} = AL.run(File.read!(Path.join(dir, "al/intents.al")))

run = fn text ->
  case AL.run(text) do
    %AL{result: {:atomic, {bindings, _, _}}} -> {:ok, bindings}
    %AL{result: {:aborted, _}} -> :rejected
  end
end

accepted? = fn text -> match?({:ok, _}, run.(text)) end
new = fn class, fields, var -> "new #{class} #{AlText.term(fields)} #{var}" end

order = %{give_kind: 1, give_max: 10, want_kind: 2, price_num: 2, price_den: 1, owner: 7}
coin = fn kind, quantity, owner -> %{kind: kind, quantity: quantity, owner: owner} end

fill = fn given, received, rest ->
  rest_goal = if rest == :filled, do: "", else: new.(:limit_order, %{order | give_max: rest}, "Rest") <> ",\n"
  rest_var = if rest == :filled, do: "filled", else: "Rest"

  accepted?.("""
  #{new.(:limit_order, order, "Order")},
  #{new.(:coin, given, "Given")},
  #{new.(:coin, received, "Received")},
  #{rest_goal}fills Order Given Received #{rest_var}.
  """)
end

bids = fn amounts ->
  amounts
  |> Enum.with_index()
  |> Enum.map_join(",\n", fn {amount, i} -> new.(:bid, %{bidder: 100 + i, amount: amount}, "B#{i}") end)
end

list = fn count -> "[" <> Enum.map_join(0..(count - 1), ", ", &"B#{&1}") <> "]" end

auction = fn reserve, amounts, winner ->
  "#{new.(:auction, %{reserve: reserve}, "Auction")},\n#{bids.(amounts)},\nwinner Auction #{list.(length(amounts))} #{winner}."
end

gated = fn issuer, holder ->
  accepted?.("""
  #{new.(:gated_order, %{want_kind: 2, want_quantity: 5, issuer: 9, claim: 1}, "Order")},
  #{new.(:credential, %{issuer: issuer, holder: holder, claim: 1}, "Credential")},
  #{new.(:coin, coin.(2, 5, 7), "Received")},
  accepts Order 300 Credential Received.
  """)
end

found =
  case run.(auction.(40, [50, 70, 60], "Winner")) do
    {:ok, bindings} -> bindings["$Winner"]
    :rejected -> nil
  end

cases = [
  {"limit order: fills all 10 for 20", true, fill.(coin.(1, 10, 3), coin.(2, 20, 7), :filled)},
  {"limit order: fills 4 for 8, and 6 stay open", true, fill.(coin.(1, 4, 3), coin.(2, 8, 7), 6)},
  {"limit order: rejects 4 for 7, below the price", false, fill.(coin.(1, 4, 3), coin.(2, 7, 7), 6)},
  {"limit order: rejects 11, above the size", false, fill.(coin.(1, 11, 3), coin.(2, 22, 7), :filled)},
  {"limit order: rejects a wrong remainder", false, fill.(coin.(1, 4, 3), coin.(2, 8, 7), 7)},
  {"limit order: rejects a payment to another owner", false, fill.(coin.(1, 10, 3), coin.(2, 20, 8), :filled)},
  {"auction: accepts the bid of 70 as the winner", true, accepted?.(auction.(40, [50, 70, 60], "B1"))},
  {"auction: rejects the bid of 60 as the winner", false, accepted?.(auction.(40, [50, 70, 60], "B2"))},
  {"auction: the same relation finds the winner, the bid of 70", true, found != nil},
  {"auction: no winner below the reserve of 80", false, accepted?.(auction.(80, [50, 70, 60], "Winner"))},
  {"gated order: accepts a holder of the credential of issuer 9", true, gated.(9, 300)},
  {"gated order: rejects a credential of issuer 8", false, gated.(8, 300)},
  {"gated order: rejects a credential of another holder", false, gated.(9, 301)}
]

failures =
  Enum.count(cases, fn {name, expected, actual} ->
    IO.puts("#{if actual == expected, do: "ok  ", else: "FAIL"} #{name}")
    actual != expected
  end)

IO.puts("auction search bound Winner to: #{inspect(found, limit: 5)}")
System.halt(if failures == 0, do: 0, else: 1)

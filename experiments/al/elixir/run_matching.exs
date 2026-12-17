# Runs al/matching.al in AL-Ex: the rule of the Matcher of crates/solver (fill the most submissions whose orders
# balance). An order is [give kind, give quantity, want kind, want quantity]. Run it from an AL-Ex 0.6.1 checkout:
#   mix run <this file> <experiments/al>
[dir] = System.argv()
Code.require_file(Path.join(dir, "elixir/al_text.ex"))
alias AnomaLocal.AlText

%AL{result: {:atomic, _}} = AL.run(File.read!(Path.join(dir, "al/matching.al")))

choose = fn submissions ->
  case AL.run("choose #{AlText.term(submissions)} Best.") do
    %AL{result: {:atomic, {bindings, _, _}}} -> bindings["$Best"]
    %AL{result: {:aborted, _}} -> :none
  end
end

a = [[1, 10, 2, 5]]
b = [[2, 5, 1, 10]]
fee = [9, 1, 9, 0]

cases = [
  {"fills both sides of a swap", [a, b], [a, b]},
  {"fills a ring of three", [[[1, 4, 2, 4]], [[2, 4, 3, 4]], [[3, 4, 1, 4]]],
   [[[1, 4, 2, 4]], [[2, 4, 3, 4]], [[3, 4, 1, 4]]]},
  {"fills nothing when no orders balance", [[[1, 1, 2, 1]], [[3, 1, 1, 1]]], :none},
  {"fills a swap with a fee order", [[[1, 10, 2, 5], fee], b], [[[1, 10, 2, 5], fee], b]},
  {"leaves out the order that wants too much", [a, [[2, 6, 1, 10]], [[2, 5, 1, 20]]], [a, [[2, 6, 1, 10]]]}
]

failures =
  Enum.count(cases, fn {name, submissions, expected} ->
    actual = choose.(submissions)
    IO.puts("#{if actual == expected, do: "ok  ", else: "FAIL"} #{name}")
    actual != expected
  end)

# Pairs of swaps of kinds 2k and 2k+1, so that every second submission has a partner.
swaps = fn count ->
  for i <- 0..(count - 1) do
    pair = div(i, 2)
    if rem(i, 2) == 0, do: [[2 * pair, 3, 2 * pair + 1, 2]], else: [[2 * pair + 1, 2, 2 * pair, 3]]
  end
end

for count <- [2, 4, 6, 8, 10, 12] do
  {us, best} = :timer.tc(fn -> choose.(swaps.(count)) end)
  IO.puts("#{count} submissions: #{length(best)} filled, #{Float.round(us / 1000, 1)} ms")
end

System.halt(if failures == 0, do: 0, else: 1)

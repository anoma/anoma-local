# Proves in zkFOL a chain of Poseidon2 S-boxes over the BN254 scalar field: y = x^5 mod p, n times. zkFOL takes no
# constant at or above 2^62, so the modulus is an argument. Run it from a zkFOL checkout:
#   mix run <this file> [n ...]
defmodule SboxChain do
  use Zkfol

  defrel chain(0, x, p, y) do
    y = x
  end

  defrel chain(n, x, p, y) do
    n > 0
    n1 = n - 1
    mod(x * x * x * x * x, p, z)
    chain(n1, z, p, y)
  end
end

p = 21_888_242_871_839_275_222_246_405_745_257_275_088_548_364_400_416_034_343_698_204_186_575_808_495_617
x = 0x0D23AE6770163C65C5D7E42C5DE38666BC669221EA4E42316D29D8950C30106C
ns = case System.argv() do
  [] -> [1, 2, 4, 8, 16]
  args -> Enum.map(args, &String.to_integer/1)
end

for n <- ns do
  expected = Enum.reduce(1..n, x, fn _, v -> rem(v ** 5, p) end)
  {us, result} =
    :timer.tc(fn ->
      try do
        run = Zkfol.eval!(SboxChain.chain(), [n, x, p, :_], []) |> Zkfol.Query.statement() |> Zkfol.compile()
        case Zkfol.Log.report(run) do
          nil -> {:error, inspect(Zkfol.Log.refusal(run), limit: 30, printable_limit: 400)}
          report -> {:ok, report}
        end
      rescue
        error -> {:error, Exception.message(error)}
      end
    end)

  case result do
    {:ok, %{prove_ms: prove, verify_ms: verify, proof_bytes: bytes} = report} ->
      IO.puts("sboxes=#{n} total_ms=#{div(us, 1000)} prove_ms=#{Float.round(prove, 1)} verify_ms=#{Float.round(verify, 1)} proof_bytes=#{bytes} expected_y=#{rem(expected, 1000)}")
      IO.inspect(report, label: "report", limit: 8)

    {:ok, other} ->
      IO.inspect(other, label: "sboxes=#{n} report", limit: 20)

    {:error, message} ->
      IO.puts("sboxes=#{n} total_ms=#{div(us, 1000)} error: #{String.slice(message, 0, 400)}")
  end
end

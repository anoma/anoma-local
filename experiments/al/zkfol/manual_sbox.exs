# Proves in zkFOL one Poseidon2 S-box over the BN254 scalar field with the reduction written out: y = x^5 - q p and
# 0 <= y < p, with q from the host. Run it from a zkFOL checkout:
#   mix run <this file>
defmodule ManualSbox do
  use Zkfol

  defrel sbox(x, p, q, y) do
    a = x * x
    b = a * a
    c = b * x
    y = c - q * p
    y >= 0
    y < p
  end
end

p = 21_888_242_871_839_275_222_246_405_745_257_275_088_548_364_400_416_034_343_698_204_186_575_808_495_617

for x <- [5000, 0x0D23AE6770163C65C5D7E42C5DE38666BC669221EA4E42316D29D8950C30106C] do
  q = div(x ** 5, p)
  run = Zkfol.eval!(ManualSbox.sbox(), [x, p, q, :_], []) |> Zkfol.Query.statement() |> Zkfol.compile()
  bits = length(Integer.digits(x, 2))

  case Zkfol.Log.report(run) do
    nil ->
      IO.puts("x bits=#{bits}: refused #{inspect(Zkfol.Log.refusal(run), limit: 6, printable_limit: 200)}")

    report ->
      IO.puts("x bits=#{bits}: proved prove_ms=#{Float.round(report.prove_ms, 1)} " <>
        "verify_ms=#{Float.round(report.verify_ms, 1)} bytes=#{report.proof_bytes}")
  end
end

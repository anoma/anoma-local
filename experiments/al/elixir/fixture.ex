# The test case of `filled()` in circuits/crates/intent_logic: an action that consumes the intent and a resource with the tag
# 43, and creates the resource of the terms. The hashes follow circuits/crates/arm.
defmodule AnomaLocal.Fixture do
  alias AnomaLocal.Poseidon2

  @domain %{commitment: 1, nullifier: 2, nullifier_key: 3, rcm: 4, psi: 5, action_tree: 8, terms: 10, public_key: 11}
  @nullifier_key 42
  @other_tag 43
  @max_resources 8

  def domain(name), do: Map.fetch!(@domain, name)
  def hash(domain, inputs), do: Poseidon2.hash([domain(domain) | inputs])

  def terms do
    %{
      want_logic_ref: 7,
      want_label_ref: 8,
      want_value_ref: 10,
      want_quantity: 4,
      receiver_nullifier_key_commitment: 9,
      want_rand_seed: 5
    }
  end

  def terms_hash(t) do
    hash(:terms, [
      t.want_logic_ref,
      t.want_label_ref,
      t.want_value_ref,
      t.want_quantity,
      t.receiver_nullifier_key_commitment,
      t.want_rand_seed
    ])
  end

  def intent do
    %{
      logic_ref: 1,
      label_ref: terms_hash(terms()),
      value_ref: 0,
      quantity: 1,
      nonce: 2,
      nullifier_key_commitment: hash(:nullifier_key, [@nullifier_key]),
      is_ephemeral: true,
      rand_seed: 3
    }
  end

  def created do
    t = terms()

    %{
      logic_ref: t.want_logic_ref,
      label_ref: t.want_label_ref,
      value_ref: t.want_value_ref,
      quantity: t.want_quantity,
      nonce: 4,
      nullifier_key_commitment: t.receiver_nullifier_key_commitment,
      is_ephemeral: false,
      rand_seed: t.want_rand_seed
    }
  end

  def commitment(r) do
    rcm = hash(:rcm, [r.rand_seed, r.nonce])

    hash(:commitment, [
      r.logic_ref,
      r.label_ref,
      r.value_ref,
      r.quantity,
      r.nonce,
      r.nullifier_key_commitment,
      if(r.is_ephemeral, do: 1, else: 0),
      rcm
    ])
  end

  def nullifier(r, key) do
    psi = hash(:psi, [r.rand_seed, r.nonce])
    hash(:nullifier, [key, r.nonce, psi, commitment(r)])
  end

  def nullifier_key, do: @nullifier_key

  def tags, do: [nullifier(intent(), @nullifier_key), @other_tag, commitment(created())]

  def nodes(tags) do
    leaves = tags ++ List.duplicate(0, @max_resources - length(tags))
    Stream.iterate(leaves, &parents/1) |> Enum.take_while(&(&1 != [])) |> Enum.to_list()
  end

  def root(tags), do: tags |> nodes() |> List.last() |> hd()

  def path(tags, index) do
    siblings =
      tags
      |> nodes()
      |> Enum.drop(-1)
      |> Enum.with_index()
      |> Enum.map(fn {level, depth} -> Enum.at(level, Bitwise.bxor(Bitwise.bsr(index, depth), 1)) end)

    %{siblings: siblings, index: index}
  end

  defp parents([]), do: []
  defp parents([_]), do: []
  defp parents([left, right | rest]), do: [hash(:action_tree, [left, right]) | parents(rest)]

  @doc "The public inputs and the private inputs of the intent logic for the consumed intent."
  def instance do
    tags = tags()

    %{
      tag: hd(tags),
      is_consumed: true,
      action_tree_root: root(tags),
      app_data_hash: 0,
      intent: intent(),
      nullifier_key: @nullifier_key,
      terms: terms(),
      created: created(),
      created_path: path(tags, 2)
    }
  end

  @doc "The inputs as a Prover.toml of circuits/crates/intent_logic."
  def prover_toml(i) do
    """
    tag = "#{hex(i.tag)}"
    is_consumed = #{i.is_consumed}
    action_tree_root = "#{hex(i.action_tree_root)}"
    app_data_hash = "#{hex(i.app_data_hash)}"
    nullifier_key = "#{hex(i.nullifier_key)}"

    [intent]
    #{resource_toml(i.intent)}
    [terms]
    #{Enum.map_join(Enum.sort(i.terms), "\n", fn {k, v} -> "#{k} = \"#{hex(v)}\"" end)}

    [created]
    #{resource_toml(i.created)}
    [created_path]
    siblings = [#{Enum.map_join(i.created_path.siblings, ", ", &"\"#{hex(&1)}\"")}]
    index = #{i.created_path.index}
    """
  end

  defp resource_toml(r) do
    Enum.map_join(Enum.sort(r), "\n", fn
      {k, v} when is_boolean(v) -> "#{k} = #{v}"
      {k, v} -> "#{k} = \"#{hex(v)}\""
    end)
  end

  @doc "The derivation of the consumed clause as a Prover.toml of noir/intent_logic_al."
  def checker_toml(i) do
    climbs =
      Enum.zip(i.created_path.siblings, 0..2)
      |> Enum.map_reduce({commitment(i.created), i.created_path.index}, fn {sibling, _}, {node, index} ->
        bit = rem(index, 2)
        {left, right} = if bit == 0, do: {node, sibling}, else: {sibling, node}
        parent = hash(:action_tree, [left, right])
        {%{bit: bit, next: div(index, 2), left: left, right: right, parent: parent}, {parent, div(index, 2)}}
      end)
      |> elem(0)

    d = %{
      consumed_clause: i.is_consumed,
      intent: fields(i.intent),
      nullifier_key: i.nullifier_key,
      terms: i.terms,
      created: fields(i.created),
      siblings: i.created_path.siblings,
      index: i.created_path.index,
      nullifier: %{
        key_commitment: hash(:nullifier_key, [i.nullifier_key]),
        psi: hash(:psi, [i.intent.rand_seed, i.intent.nonce]),
        commitment: commitment_call(i.intent)
      },
      terms_hash: terms_hash(i.terms),
      created_commitment: commitment_call(i.created),
      climbs: climbs
    }

    """
    tag = "#{hex(i.tag)}"
    is_consumed = #{i.is_consumed}
    action_tree_root = "#{hex(i.action_tree_root)}"
    app_data_hash = "#{hex(i.app_data_hash)}"

    """ <> toml_table("d", d)
  end

  defp commitment_call(r) do
    %{
      rcm: hash(:rcm, [r.rand_seed, r.nonce]),
      ephemeral: if(r.is_ephemeral, do: 1, else: 0),
      ephemeral_clause: r.is_ephemeral,
      commitment: commitment(r)
    }
  end

  defp fields(r), do: %{r | is_ephemeral: if(r.is_ephemeral, do: 1, else: 0)}

  defp toml_table(name, map) do
    {tables, values} = Enum.split_with(Enum.sort(map), fn {_, v} -> is_map(v) or (is_list(v) and is_map(hd(v))) end)

    "[#{name}]\n" <>
      Enum.map_join(values, "", fn {k, v} -> "#{k} = #{toml_value(v)}\n" end) <>
      Enum.map_join(tables, "", fn
        {k, v} when is_map(v) -> "\n" <> toml_table("#{name}.#{k}", v)
        {k, list} -> Enum.map_join(list, "", &("\n[[#{name}.#{k}]]\n" <> toml_body(&1)))
      end)
  end

  defp toml_body(map), do: Enum.map_join(Enum.sort(map), "", fn {k, v} -> "#{k} = #{toml_value(v)}\n" end)

  defp toml_value(v) when is_boolean(v), do: to_string(v)
  defp toml_value(v) when is_integer(v), do: "\"#{hex(v)}\""
  defp toml_value(v) when is_list(v), do: "[" <> Enum.map_join(v, ", ", &toml_value/1) <> "]"

  def hex(n), do: "0x" <> String.pad_leading(Integer.to_string(n, 16), 64, "0")
end

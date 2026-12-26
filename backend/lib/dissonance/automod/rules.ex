defmodule Dissonance.AutoMod.Rules do
  @moduledoc """
  Assisted moderation's own checks, run on every message of a server that has it on. Free
  and local: nothing leaves the server here.

  `check/2` returns what the rules are sure about (`flags`: the owner's banned words, scam
  links, the same message over and over, mass mentions) and whether the message only looks
  suspect (`suspect`: insults, threats, slurs, sexual or self-harm words, in Portuguese,
  English and Spanish, also written with numbers for letters). A suspect message goes to
  Claude (`Dissonance.AutoMod.Classifier`), which reads it in context: most of these words
  are friends joking.
  """

  # Words and stems that make a message worth a closer look (folded: lowercase, no accents,
  # numbers read as letters). Never flagged by themselves.
  @suspect ~w(
    matar mato morra morre morrer suicid sematar semata kys killyourself kill murder
    estupr rape stupr violad nude nudes pedo pedofil cp nsfw porn putaria
    macaco crioulo preto_safado viado bicha sapatao traveco retardad mongol aleijad
    nazi hitler heil judeu_ terrorist bomba bomb atirar shoot
    puta puto caralho porra merda fdp vsf vtnc otario idiota imbecil lixo verme nojento
    bitch whore slut cunt fag faggot nigg retard idiot trash
    pendejo puta_madre maricon mierda cabron
  )

  # Phrases (folded) of scams that run in chats: free Nitro, fake giveaways, "check my
  # stream" with a link.
  @scam_phrases ["free nitro", "nitro gratis", "nitro gratuito", "steam gift", "gift card", "airdrop",
                 "claim your", "resgate seu", "ganhe gratis", "sorteio de skins", "free skins", "@everyone http"]

  # Sites people log into, which scams imitate: a link whose host looks like one of these but
  # isn't it (or a subdomain of it) is a scam ("dlscord.com", "disc0rd-nitro.xyz").
  @genuine %{
    "discord" => ~w(discord.com discord.gg discordapp.com discord.media discordapp.net discord.new discord.gift),
    "steamcommunity" => ~w(steamcommunity.com),
    "steampowered" => ~w(steampowered.com)
  }

  @doc """
  `content`: the message. Options: `words` (the owner's banned words), `recent` (the same
  author's other messages in this server in the last minute, newest first).

  Returns `%{flags: [{category, severity}], suspect: boolean}`.
  """
  def check(content, opts \\ []) when is_binary(content) do
    folded = fold(content)
    words = Keyword.get(opts, :words, [])
    recent = Keyword.get(opts, :recent, [])

    flags =
      []
      |> add(banned?(folded, words), {"words", "medium"})
      |> add(scam?(folded), {"scam", "high"})
      |> add(repeated?(content, recent), {"spam", "low"})
      |> add(mass_mentions?(content), {"mentions", "medium"})
      |> Enum.reverse()

    %{flags: flags, suspect: suspect?(folded)}
  end

  defp add(acc, true, flag), do: [flag | acc]
  defp add(acc, false, _), do: acc

  @doc "Lowercase, no accents, the usual numbers and symbols read as letters, spaces squeezed."
  def fold(text) do
    text
    |> String.downcase()
    |> :unicode.characters_to_nfd_binary()
    |> String.replace(~r/\p{Mn}/u, "")
    |> String.replace(["0", "1", "3", "4", "5", "7", "@", "$"], fn
      "0" -> "o"
      "1" -> "i"
      "3" -> "e"
      "4" -> "a"
      "5" -> "s"
      "7" -> "t"
      "@" -> "a"
      "$" -> "s"
    end)
    |> String.replace(~r/\s+/u, " ")
  end

  defp tokens(folded), do: String.split(folded, ~r/[^a-z_]+/, trim: true)

  # A banned word as a whole word (or a phrase anywhere), folded the same way.
  defp banned?(_folded, []), do: false

  defp banned?(folded, words) do
    padded = " " <> String.replace(folded, ~r/[^a-z ]+/, " ") <> " "

    Enum.any?(words, fn w ->
      case fold(w) |> String.replace(~r/[^a-z ]+/, " ") |> String.trim() do
        "" -> false
        word -> String.contains?(padded, " " <> word <> " ")
      end
    end)
  end

  defp scam?(folded) do
    Enum.any?(@scam_phrases, &String.contains?(folded, &1)) or Enum.any?(hosts(folded), &lookalike?/1)
  end

  # The hosts of the links in a (folded) message.
  defp hosts(folded) do
    ~r/(?:https?:\/\/)?((?:[a-z0-9-]+\.)+[a-z]{2,})(?:[\/:?#]|\s|$)/
    |> Regex.scan(folded, capture: :all_but_first)
    |> Enum.map(&hd/1)
  end

  # Looks like a brand (letters swapped for look-alikes already folded; "l" read as "i") but
  # isn't one of its domains.
  defp lookalike?(host) do
    squashed = host |> String.replace("l", "i") |> String.replace(~r/[^a-z]/, "")

    Enum.any?(@genuine, fn {brand, domains} ->
      brand_sq = String.replace(brand, "l", "i")
      String.contains?(squashed, brand_sq) and not Enum.any?(domains, &(host == &1 or String.ends_with?(host, "." <> &1)))
    end)
  end

  # The third time the same text in a minute (the two before and this one).
  defp repeated?(content, recent) do
    text = content |> String.downcase() |> String.trim()
    text != "" and Enum.count(recent, &(&1 |> String.downcase() |> String.trim() == text)) >= 2
  end

  defp mass_mentions?(content) do
    Regex.match?(~r/@(everyone|here)\b/, content) or
      length(Regex.scan(~r/(?<![\w])@[\p{L}\p{N}_.-]{2,}/u, content)) >= 6
  end

  defp suspect?(folded) do
    toks = tokens(folded)
    joined = Enum.join(toks, "")

    Enum.any?(@suspect, fn stem ->
      stem = String.replace(stem, "_", "")
      Enum.any?(toks, &String.starts_with?(&1, stem)) or (String.length(stem) >= 6 and String.contains?(joined, stem))
    end)
  end
end

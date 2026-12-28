import { useState } from "react";
import {
  addNoteToAnki,
  getAnkiTargetDeck,
  getAnkiTargetModel,
  getCardInfoFromTerm,
  getDictionaryMetadata,
  getTermHtml,
  lookupAll,
  scanText,
} from "./ffi";
import React from "react";
import { convertFileSrc } from "@tauri-apps/api/core";

export default function Lookup() {
  const [searchTerm, setSearchTerm] = useState<string>("");
  const [kanjiResults, setKanjiResults] = useState<KanjiInfo[]>([]);
  const [vocabResults, setVocabResults] = useState<TermInfo[]>([]);
  const [activeTab, setActiveTab] = useState<"kanji" | "vocab">("vocab");
  const [hasSearched, setHasSearched] = useState<boolean>(false); // Tracks if any search has been performed

  // The words of the sentence in the search box, once it has been split
  const [segments, setSegments] = useState<ScanSegment[]>([]);

  // Split what is in the search box into words that can be clicked to look them up
  const handleScan = async () => {
    try {
      setSegments(await scanText(searchTerm));
    } catch (error) {
      console.error("Error splitting the sentence:", error);
      setSegments([]);
    }
  };

  const handleSearch = async (query: string = searchTerm) => {
    const term = query.trim();
    setHasSearched(true); // Always set to true when search is attempted

    if (term === "") {
      return; // Do not proceed with an empty search term
    }

    let fetchedKanji: KanjiInfo[] = [];
    let fetchedTerms: TermInfo[] = [];

    try {
      const lookup: TermOrKanji[] = await lookupAll(term);
      // Split the lookup into two parts: one for Kanji and one for Terms
      fetchedKanji = lookup
        .filter((item) => "Kanji" in item)
        .map((item) => item.Kanji);
      fetchedTerms = lookup
        .filter((item) => "Term" in item)
        .map((item) => item.Term);
      setKanjiResults(fetchedKanji);
      setVocabResults(fetchedTerms);
    } catch (error) {
      console.error("Error fetching data:", error);
      setKanjiResults([]);
      setVocabResults([]);
    }
  };

  return (
    <div className="flex flex-col items-center min-h-screen bg-base-100 text-base-content py-4 px-2">
      {/* Header and Search Section */}
      <div className="w-full max-w-4xl flex flex-col items-center pt-8 pb-6">
        <h1 className="text-5xl font-extrabold mb-4 text-primary drop-shadow-lg">
          Lookup
        </h1>
        <p className="text-xl mb-6 text-base-content text-opacity-80">
          日英辞書
        </p>

        <div className="form-control w-full max-w-2xl">
          <label className="input-group input-group-lg shadow-xl rounded-box w-full flex">
            <input
              type="text"
              placeholder="Type in Japanese, Romaji, or English..."
              className="input input-bordered input-lg bg-base-300 text-base-content placeholder-base-content placeholder-opacity-60 focus:outline-none focus:border-primary flex-grow"
              value={searchTerm}
              onChange={(e) => setSearchTerm(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  handleSearch();
                }
              }}
            />
            <button
              className="btn btn-primary btn-lg px-6 flex-none"
              onClick={() => handleSearch()}
            >
              Search
            </button>
            <button
              className="btn btn-neutral btn-lg px-6 flex-none"
              onClick={handleScan}
              title="Split a sentence into words"
            >
              Split
            </button>
          </label>
          {segments.length > 0 && (
            <p className="mt-4 text-xl leading-loose">
              {segments.map((segment) =>
                segment.term ? (
                  <button
                    key={segment.start}
                    className="link link-hover link-primary mx-0.5"
                    title={
                      segment.inflection
                        ? `${segment.inflection.reasons.join(", ")} of ${segment.term}`
                        : segment.term
                    }
                    onClick={() => handleSearch(segment.term)}
                  >
                    {segment.text}
                  </button>
                ) : (
                  <span key={segment.start}>{segment.text}</span>
                ),
              )}
            </p>
          )}
        </div>
      </div>

      {/* Results Section - Conditionally rendered based on hasSearched */}
      {hasSearched && (
        <div className="w-full max-w-4xl bg-base-200 p-6 rounded-lg shadow-xl min-h-[350px] overflow-hidden border border-base-300 mt-6">
          <h2 className="text-2xl font-bold mb-4 text-secondary border-b-2 border-base-300 pb-2">
            Results:
          </h2>

          {/* Tabs */}
          <div role="tablist" className="tabs tabs-boxed mb-4 bg-base-300">
            <a
              role="tab"
              className={`tab ${activeTab === "vocab" ? "tab-active" : ""}`}
              onClick={() => setActiveTab("vocab")}
            >
              Vocabulary{" "}
              {hasSearched &&
                vocabResults.length > 0 &&
                `(${vocabResults.length})`}
            </a>
            <a
              role="tab"
              className={`tab ${activeTab === "kanji" ? "tab-active" : ""}`}
              onClick={() => setActiveTab("kanji")}
            >
              Kanji{" "}
              {hasSearched &&
                kanjiResults.length > 0 &&
                `(${kanjiResults.length})`}
            </a>
          </div>

          {/* Tab Content - Kanji */}
          {activeTab === "kanji" && (
            <div className="space-y-4">
              {kanjiResults.length > 0 ? (
                kanjiResults.map((kanji) => (
                  <KanjiCard key={kanji.character} kanji={kanji} />
                ))
              ) : (
                <div className="flex flex-col items-center justify-center h-full text-base-content text-opacity-70 py-8">
                  <p className="text-xl mb-3">
                    No Kanji found for "{searchTerm}".
                  </p>
                  <p className="text-base text-center">
                    Try a different search term (e.g. "日").
                  </p>
                </div>
              )}
            </div>
          )}

          {/* Tab Content - Vocabulary */}
          {activeTab === "vocab" && (
            <div className="space-y-4">
              {vocabResults.length > 0 ? (
                vocabResults.map((term, index) => (
                  <TermCard key={index} term={term} />
                ))
              ) : (
                <div className="flex flex-col items-center justify-center h-full text-base-content text-opacity-70 py-8">
                  <p className="text-xl mb-3">
                    No results found for "{searchTerm}".
                  </p>
                  <p className="text-base text-center">
                    Try a different search term (e.g. "日本語").
                  </p>
                </div>
              )}
            </div>
          )}
        </div>
      )}
    </div>
  );
}

const KanjiCard: React.FC<KanjiCardProps> = ({ kanji }) => {
  return (
    <div className="bg-base-100 p-4 rounded-md border border-base-300">
      <h2 className="text-2xl font-bold text-secondary mb-2">
        {kanji.character}
      </h2>
      {kanji.onyomi.length > 0 && (
        <p className="text-base text-base-content">
          <strong className="text-primary">On'yomi:</strong>{" "}
          {kanji.onyomi.join(", ")}
        </p>
      )}
      {kanji.kunyomi.length > 0 && (
        <p className="text-base text-base-content mt-1">
          <strong className="text-primary">Kun'yomi:</strong>{" "}
          {kanji.kunyomi.join(", ")}
        </p>
      )}
      {kanji.meanings.length > 0 && <KanjiMeanings meanings={kanji.meanings} />}
      {kanji.tags.length > 0 && <EntryTags tags={kanji.tags} />}
    </div>
  );
};

const KanjiMeanings: React.FC<{ meanings: Meaning[] }> = ({ meanings }) => {
  const [sourceOrder, setSourceOrder] = React.useState<number[]>([]);

  // Fetch the source order when the component mounts.
  React.useEffect(() => {
    getDictionaryMetadata()
      .then((meta) => {
        setSourceOrder(meta.source_order);
      })
      .catch((err) => console.error("Failed to get source order:", err));
  }, []);

  // Group meanings by source
  const groupedMeanings = meanings.reduce(
    (acc, meaning) => {
      const sourceTitle = meaning.source.title;
      if (!acc[sourceTitle]) {
        acc[sourceTitle] = { source: meaning.source, meanings: [] };
      }
      acc[sourceTitle].meanings.push(meaning.meaning);
      return acc;
    },
    {} as Record<string, { source: Source; meanings: string[] }>,
  );

  const sortedGroups = Object.values(groupedMeanings).sort((a, b) => {
    if (sourceOrder.length === 0) return 0; // Don't sort if order hasn't loaded yet.
    const indexA = sourceOrder.indexOf(a.source.source_id);
    const indexB = sourceOrder.indexOf(b.source.source_id);
    if (indexA === -1) return 1; // Put items not in the order list at the end.
    if (indexB === -1) return -1;
    return indexA - indexB;
  });

  return (
    <div className="mt-1">
      <strong className="text-primary">
        {Object.keys(groupedMeanings).length > 1 ? "Meanings:" : "Meaning:"}
      </strong>{" "}
      {sortedGroups.map((group, groupIndex) => (
        <div
          key={group.source.source_id}
          className="mt-2 p-3 bg-base-200 rounded-md border border-base-300"
        >
          <p className="text-sm text-info mb-1"> {group.source.title}</p>
          <p className="text-base text-base-content whitespace-pre-line">
            {group.meanings.join("\n")}
          </p>
          {groupIndex < sortedGroups.length - 1 && (
            <hr className="border-base-300 my-3" />
          )}
        </div>
      ))}
    </div>
  );
};

const TermCard: React.FC<TermCardProps> = ({ term }) => {
  // State to hold the definitions with their fetched HTML content
  const [definitionsWithHtml, setDefinitionsWithHtml] = React.useState<
    Array<{ source: Source; html: string }>
  >([]);
  const [isAdded, setIsAdded] = React.useState(false);

  React.useEffect(() => {
    const fetchAllDefinitionHtml = async () => {
      const fetchedHtmlPromises = term.definitions.map(async (def) => {
        try {
          const html = await getTermHtml(def);
          return { source: def.source, html: html };
        } catch (error) {
          console.error("Error fetching definition HTML:", error);
          return {
            source: def.source,
            html: "<p>Error loading definition.</p>",
          };
        }
      });
      const resolvedHtml = await Promise.all(fetchedHtmlPromises);
      setDefinitionsWithHtml(resolvedHtml);
    };

    // Only fetch if there are definitions and if they haven't been fetched yet
    // Or if the term object itself changes (e.g., a new search term)
    if (term.definitions.length > 0) {
      fetchAllDefinitionHtml();
    } else {
      setDefinitionsWithHtml([]); // Clear if no definitions
    }
  }, [term]); // Re-run effect if the term object changes

  // Replace readings with pitch where we have pitch data
  const readingsWithPitch: string[] = [];
  term.readings.forEach((reading) => {
    const pitchData = term.pitch.filter((p) => p.reading === reading);
    if (pitchData.length === 0) {
      readingsWithPitch.push(reading);
    } else {
      for (const p of pitchData) {
        readingsWithPitch.push(`${reading} (${p.downstep_position})`);
      }
    }
  });

  // Add term to Anki
  const addTermToAnki = async () => {
    if (isAdded) {
      return;
    }
    try {
      const cardInfo = await getCardInfoFromTerm(term);
      // Get deck and model names from settings
      const deckName = await getAnkiTargetDeck();
      if (!deckName) {
        console.error("No Anki deck configured.");
        return;
      }
      const modelName = await getAnkiTargetModel();
      if (!modelName) {
        console.error("No Anki model configured.");
        return;
      }
      await addNoteToAnki(deckName, modelName, cardInfo);
      setIsAdded(true);
    } catch (err) {
      console.error("Failed to add note to Anki:", err);
    }
  };

  return (
    <div className="bg-base-100 p-4 rounded-md border border-base-300">
      <div className="flex items-center justify-between">
        <h2 className="text-2xl font-bold text-secondary mb-2">{term.term}</h2>
        <button
          className="btn btn-secondary p-2"
          onClick={addTermToAnki}
          disabled={isAdded}
        >
          {isAdded ? "Added" : "Add to Anki"}
        </button>
      </div>
      {term.inflection && (
        <p className="text-sm text-base-content/70 mb-2">
          {term.inflection.inflected} ← {term.inflection.reasons.join(", ")} of{" "}
          {term.inflection.base}
        </p>
      )}
      {readingsWithPitch.length > 0 && (
        <p className="text-base text-base-content">
          <strong className="text-primary">
            {readingsWithPitch.length > 1 ? "Readings:" : "Reading:"}
          </strong>{" "}
          {readingsWithPitch.join(", ")}
        </p>
      )}
      {term.ipa.length > 0 && (
        <p className="text-base text-base-content mt-1">
          <strong className="text-primary">IPA:</strong>{" "}
          {term.ipa.map((i) => `${i.reading}: [${i.ipa}]`).join(", ")}
        </p>
      )}
      {/* Pass the pre-fetched HTML definitions to TermDefinitions */}
      {definitionsWithHtml.length > 0 && (
        <TermDefinitions preFetchedDefinitions={definitionsWithHtml} />
      )}
      {term.tags.length > 0 && <EntryTags tags={term.tags} />}
      {term.frequencies.length > 0 && (
        <TermFrequencies frequencies={term.frequencies} />
      )}
    </div>
  );
};

/**
 * Converts all <img src="ABSOLUTE PATH"> in the HTML string to use Tauri's asset protocol.
 * @param {string} html - The raw HTML string.
 * @returns {string} - The processed HTML string with converted image sources.
 */
function convertImgSrcsForTauri(html: string): string {
  // Regex to match <img ... src="..." ...>
  return html.replace(
    /<img([^>]+)src=["']([^"']+)["']([^>]*)>/gi,
    (match, beforeSrc, src, afterSrc) => {
      // Only convert if src is an absolute path (starts with / or a drive letter)
      if (/^(\/|[a-zA-Z]:[\\/])/.test(src)) {
        const tauriSrc = convertFileSrc(src);
        return `<img${beforeSrc}src="${tauriSrc}"${afterSrc}>`;
      }
      return match;
    },
  );
}

const TermDefinitions: React.FC<{
  preFetchedDefinitions: PreFetchedDefinition[];
}> = ({ preFetchedDefinitions }) => {
  const [sourceOrder, setSourceOrder] = React.useState<number[]>([]);

  React.useEffect(() => {
    getDictionaryMetadata()
      .then((meta) => setSourceOrder(meta.source_order))
      .catch((err) => console.error("Failed to get source order:", err));
  }, []);

  // Group definitions by their source
  const groupedDefinitions = preFetchedDefinitions.reduce(
    (acc, def) => {
      const sourceTitle = def.source.title;
      if (!acc[sourceTitle]) {
        acc[sourceTitle] = { source: def.source, htmls: [] };
      }
      acc[sourceTitle].htmls.push(def.html);
      return acc;
    },
    {} as Record<string, { source: Source; htmls: string[] }>,
  );

  const sortedGroups = Object.values(groupedDefinitions).sort((a, b) => {
    if (sourceOrder.length === 0) return 0; // Don't sort if order hasn't loaded yet.
    const indexA = sourceOrder.indexOf(a.source.source_id);
    const indexB = sourceOrder.indexOf(b.source.source_id);
    if (indexA === -1) return 1; // Put items not in the order list at the end.
    if (indexB === -1) return -1;
    return indexA - indexB;
  });

  return (
    <div className="mt-1">
      <strong className="text-primary">
        {Object.keys(groupedDefinitions).length > 1
          ? "Definitions:"
          : "Definition:"}
      </strong>
      {sortedGroups.map((group, groupIndex) => (
        <div
          key={group.source.source_id}
          className="mt-2 p-3 bg-base-200 rounded-md border border-base-300"
        >
          <p className="text-sm text-info mb-1">{group.source.title}</p>
          {group.htmls.map((htmlString, defIndex) => (
            <div
              key={defIndex}
              dangerouslySetInnerHTML={{
                __html: convertImgSrcsForTauri(htmlString),
              }}
              className={`definition-card ${defIndex > 0 ? "mt-2 pt-2 border-t border-base-300" : ""}`}
            />
          ))}
          {groupIndex < sortedGroups.length - 1 && (
            <hr className="border-base-300 my-3" />
          )}
        </div>
      ))}
    </div>
  );
};

const TermFrequencies: React.FC<TermFrequenciesProps> = ({ frequencies }) => {
  if (frequencies.length === 0) {
    return null; // Don't render anything if there are no frequencies
  }

  return (
    <div className="flex flex-wrap gap-2 mt-2">
      {frequencies.map((freq) => (
        <span className="badge badge-base-content badge-outline cursor-help text-xs">
          {freq.source.title}: {freq.frequency}
          {freq.of_reading ? " (in kana)" : ""}
        </span>
      ))}
    </div>
  );
};

const EntryTags: React.FC<{ tags: Tag[] }> = ({ tags }) => {
  return (
    <div className="flex flex-wrap gap-2 mt-2">
      {tags.map((tag, tagIndex) => (
        <div
          key={tagIndex}
          className="tooltip tooltip-right"
          data-tip={
            tag.description
              ? `${tag.description} (${tag.source.title})`
              : tag.source.title
          }
        >
          <span className="badge badge-accent badge-outline cursor-help text-xs">
            {tag.name}
          </span>
        </div>
      ))}
    </div>
  );
};

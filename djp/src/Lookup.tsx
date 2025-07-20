import { useState } from 'react';
import { formatKanjiForDisplay, isSingleCJKCharacter } from './helpers';
import { lookupKanji, lookupKanjiByMeaning, lookupKanjiByReading } from './ffi';

export default function Lookup() {
  const [searchTerm, setSearchTerm] = useState<string>('');
  const [kanjiResults, setKanjiResults] = useState<FormattedKanjiSource[]>([]);
  const [vocabResults, setVocabResults] = useState<string[]>([]);
  const [activeTab, setActiveTab] = useState<'kanji' | 'vocab'>('kanji');
  const [hasSearched, setHasSearched] = useState<boolean>(false); // Tracks if any search has been performed

  const handleSearch = async () => {
    const term = searchTerm.trim();
    setHasSearched(true); // Always set to true when search is attempted

    if (term === '') {
      return; // Do not proceed with an empty search term
    }

    let fetchedKanji: KanjiInfo[] = [];

    try {
      if (isSingleCJKCharacter(term)) {
        // Attempt lookup_kanji for a single CJK character
        // If we had a single CJK character that returned a result, that means we must have had a kanji character, so there's no need to check by reading or meaning
        const result = await lookupKanji(term);
        if (result) {
          fetchedKanji = [result];
        } else {
          // If lookup_kanji fails, try by reading and meaning
          const byReading = await lookupKanjiByReading(term);
          const byMeaning = await lookupKanjiByMeaning(term);
          fetchedKanji = [...byReading, ...byMeaning];
        }
      } else {
        // For multiple characters or non-CJK, we can skip the single character check
        const byReading = await lookupKanjiByReading(term);
        const byMeaning = await lookupKanjiByMeaning(term);
        fetchedKanji = [...byReading, ...byMeaning];
      }

      // Format and set Kanji results if any were found
      if (fetchedKanji.length > 0) {
        // If multiple KanjiInfo objects are returned, you might want to format them all
        const formattedResults = fetchedKanji.flatMap(kanji => formatKanjiForDisplay(kanji));
        setKanjiResults(formattedResults);
      } else {
        // If no Kanji results, ensure the state is empty
        setKanjiResults([]);
      }

      // Simulate Vocabulary results (arbitrary HTML)
      // Make this conditional or always return something for testing
      if (term.includes('vocab')) { // Example: search "test vocab" to get results
        setVocabResults([
          `<div><h3 class="text-xl font-semibold text-secondary mb-1">単語: ${term}</h3><p class="text-lg text-base-content">This is a <strong>vocabulary</strong> entry with <em>mixed</em> HTML.</p><ul class="list-disc list-inside"><li><span class="font-bold">Definition 1:</span> First meaning.</li><li><span class="font-bold">Definition 2:</span> Second meaning.</li></ul></div>`,
          `<div><h3 class="text-xl font-semibold text-secondary mb-1">例文: ${term} in a Sentence</h3><p class="text-lg text-base-content">彼は毎日<strong class="text-accent">${term}</strong>を勉強しています。</p></div>`,
        ]);
      } else {
        setVocabResults([]);
      }

    } catch (error) {
      console.error('Error fetching Kanji data:', error);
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
                if (e.key === 'Enter') {
                  handleSearch();
                }
              }}
            />
            <button className="btn btn-primary btn-lg px-6 flex-none" onClick={handleSearch}>
              Search
            </button>
          </label>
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
              className={`tab ${activeTab === 'kanji' ? 'tab-active' : ''}`}
              onClick={() => setActiveTab('kanji')}
            >
              Kanji
            </a>
            <a
              role="tab"
              className={`tab ${activeTab === 'vocab' ? 'tab-active' : ''}`}
              onClick={() => setActiveTab('vocab')}
            >
              Vocabulary
            </a>
          </div>

          {/* Tab Content - Kanji */}
          {activeTab === 'kanji' && (
            <div className="space-y-4">
              {kanjiResults.length > 0 ? (
                kanjiResults.map((kanji) => (
                  <KanjiCard key={kanji.source.source_id} kanji={kanji} />
                ))
              ) : (
                <div className="flex flex-col items-center justify-center h-full text-base-content text-opacity-70 py-8">
                  <p className="text-xl mb-3">No Kanji found for "{searchTerm}".</p>
                  <p className="text-base text-center">
                    Try a different search term (e.g. "日").
                  </p>
                </div>
              )}
            </div>
          )}

          {/* Tab Content - Vocabulary */}
          {activeTab === 'vocab' && (
            <div className="space-y-4">
              {vocabResults.length > 0 ? (
                vocabResults.map((result, index) => (
                  <div
                    key={index}
                    className="bg-base-100 p-4 rounded-md shadow-md border border-base-300"
                    dangerouslySetInnerHTML={{ __html: result }}
                  />
                ))
              ) : (
                <div className="flex flex-col items-center justify-center h-full text-base-content text-opacity-70 py-8">
                  <p className="text-xl mb-3">No results found for "{searchTerm}".</p>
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
    <div className="bg-base-100 p-4 rounded-md shadow-md border border-base-300">
      <h2 className="text-2xl font-bold text-secondary mb-2">
        {kanji.character}
      </h2>
      {kanji.onyomi.length > 0 && (
        <p className="text-base text-base-content">
          <strong className="text-primary">On'yomi:</strong> {kanji.onyomi.join(', ')}
        </p>
      )}
      {kanji.kunyomi.length > 0 && (
        <p className="text-base text-base-content mt-1">
          <strong className="text-primary">Kun'yomi:</strong> {kanji.kunyomi.join(', ')}
        </p>
      )}
      {kanji.meanings.length > 0 && (
        <p className="text-base text-base-content mt-1">
          <strong className="text-primary">Meaning(s):</strong> {kanji.meanings.join('; ')}
        </p>
      )}
      {kanji.tags.length > 0 &&
        <KanjiTags tags={kanji.tags} />
      }
      <p className="text-sm text-base-content text-opacity-70 mt-2">Source: {kanji.source.title}</p>
    </div>
  );
};

const KanjiTags: React.FC<{ tags: Tag[] }> = ({ tags }) => {
  return (
    <div className="flex flex-wrap gap-2 mt-2">
      {tags.map((tag, tagIndex) => (
        <div key={tagIndex} className="tooltip tooltip-right" data-tip={tag.description}>
          <span className="badge badge-accent badge-outline cursor-help text-xs">
            {tag.name}
          </span>
        </div>
      ))}
    </div>
  );
};

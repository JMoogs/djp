import { useState } from 'react';

export default function Lookup() {
  const [searchTerm, setSearchTerm] = useState<string>('');
  // results now stores HTML strings
  const [results, setResults] = useState<string[]>([]);

  const handleSearch = async () => {
    // In a real application, you'd call your Rust backend which would return HTML strings
    // For demonstration, let's simulate some HTML results
    if (searchTerm.trim() !== '') {
      setResults([
        `<div><h3 class="text-xl font-semibold text-primary mb-1">Result 1: ${searchTerm} - 漢字</h3><p class="text-lg text-base-content">This is an **example** of <em>arbitrary</em> HTML output for kanji.</p></div>`,
        `<div><h3 class="text-xl font-semibold text-secondary mb-1">Result 2: ${searchTerm} - 単語</h3><p class="text-lg text-base-content">This shows <span class="text-accent">vocabulary</span> with <a href="#" class="link link-primary">links</a>.</p></div>`,
        `<div><h3 class="text-xl font-semibold text-info mb-1">Result 3: ${searchTerm} - 例文</h3><p class="text-lg text-base-content">Here's an example sentence: 今日は<strong class="text-error">暑い</strong>です。</p></div>`,
      ]);
    } else {
      setResults([]);
    }
  };

  return (
    <div className="flex flex-col items-center min-h-screen bg-base-100 text-base-content py-4 px-2">
      {/* Header and Search Section */}
      <div className="w-full max-w-4xl flex flex-col items-center pt-8 pb-6">
        <h1 className="text-5xl font-extrabold mb-4 text-primary drop-shadow-lg">
          Jisho Style Lookup
        </h1>
        <p className="text-lg mb-6 text-base-content text-opacity-80">
          Japanese-English Dictionary 📚
        </p>

        <div className="form-control w-full max-w-2xl">
          <label className="input-group input-group-lg shadow-xl rounded-box">
            <input
              type="text"
              placeholder="Type in Japanese, Romaji, or English..."
              className="input input-bordered input-lg w-full bg-base-300 text-base-content placeholder-base-content placeholder-opacity-60 focus:outline-none focus:border-primary"
              value={searchTerm}
              onChange={(e) => setSearchTerm(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') {
                  handleSearch();
                }
              }}
            />
            <button className="btn btn-primary btn-lg px-6" onClick={handleSearch}>
              Search
            </button>
          </label>
        </div>
      </div>

      {/* Results Section */}
      <div className="w-full max-w-4xl bg-base-200 p-6 rounded-lg shadow-xl min-h-[350px] overflow-hidden border border-base-300">
        <h2 className="text-2xl font-bold mb-4 text-secondary border-b-2 border-base-300 pb-2">
          Results:
        </h2>
        {results.length > 0 ? (
          <div className="space-y-4">
            {results.map((result, index) => (
              <div
                key={index}
                className="bg-base-100 p-4 rounded-md shadow-md border border-base-300 transition-transform transform hover:scale-[1.005]"
                // Use dangerouslySetInnerHTML to render arbitrary HTML
                dangerouslySetInnerHTML={{ __html: result }}
              />
            ))}
          </div>
        ) : (
          <div className="flex flex-col items-center justify-center h-full text-base-content text-opacity-70 py-8">
            <p className="text-xl mb-3">No results found.</p>
            <p className="text-base text-center">
              Enter a Japanese word, kanji, or an English word in the search box above to get started!
            </p>
          </div>
        )}
      </div>
    </div>
  );
}

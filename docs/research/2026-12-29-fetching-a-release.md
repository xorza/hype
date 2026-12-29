# What a fetch of a release takes, by what is left out

`git` 2.98 over `https` from a common host, each into a new bare repository, `--depth=1 --no-tags`, two runs of the first two rows and one of the others. The first repository is
source alone, 49 files that are read. The second is a game with 350 MB of models, pictures and sounds, of which 19 small files are read.

| What is asked for | Source alone | With 350 MB |
| --- | --- | --- |
| Every file | 0.8 s, 1.1 s; 384 KB | 17.3 s, 20.0 s; 358 MB |
| `--filter=blob:none`, then the files by their ids | 1.7 s, 1.8 s; 300 KB | 1.6 s, 1.7 s; 144 KB |
| `--filter=blob:limit=1m` | 0.9 s; 384 KB | 2.1 s; 27 MB |
| `--filter=blob:limit=256k` | 0.9 s; 384 KB | 1.3 s; 4 MB |

- `ls-tree -l` in such a repository fetches each file that was left out, one at a time, for its size. `ls-tree` without `-l` fetches none.
- `git cat-file --batch` fetches one that was left out as it comes to it.
- The largest source of this repository is 231 KB, a table.

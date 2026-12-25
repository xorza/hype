// Writes requests as `tests/crypto/harness` reads them, and beside them what Go answers.
package main

import (
	"bufio"
	"crypto/hkdf"
	"crypto/hmac"
	"crypto/md5"
	"crypto/sha1"
	"crypto/sha256"
	"crypto/sha3"
	"crypto/sha512"
	"encoding/hex"
	"fmt"
	"hash"
	"math/rand/v2"
	"os"
	"strconv"

	"golang.org/x/crypto/chacha20poly1305"
)

var hashes = []struct {
	name string
	new  func() hash.Hash
}{
	{"md5", md5.New}, {"sha1", sha1.New}, {"sha224", sha256.New224}, {"sha256", sha256.New}, {"sha384", sha512.New384},
	{"sha512", sha512.New}, {"sha512_224", sha512.New512_224}, {"sha512_256", sha512.New512_256},
	{"sha3_224", func() hash.Hash { return sha3.New224() }}, {"sha3_256", func() hash.Hash { return sha3.New256() }},
	{"sha3_384", func() hash.Hash { return sha3.New384() }}, {"sha3_512", func() hash.Hash { return sha3.New512() }},
}

type peer struct {
	*rand.Rand
	requests, answers *bufio.Writer
}

// bytes gives some, whose number is as likely small as large, and which are all alike now and then, as carries hide
// where every bit is by chance.
func (p *peer) bytes(max int) []byte {
	b := make([]byte, p.IntN(1<<p.IntN(bitsOf(max)+1)))
	return p.fill(b)
}

func (p *peer) exactly(n int) []byte { return p.fill(make([]byte, n)) }

func (p *peer) fill(b []byte) []byte {
	kind := p.IntN(8)
	for i := range b {
		switch kind {
		case 0:
			b[i] = 0
		case 1:
			b[i] = 0xff
		default:
			b[i] = byte(p.Uint32())
		}
	}
	return b
}

func bitsOf(n int) int {
	bits := 0
	for n > 1 {
		n >>= 1
		bits++
	}
	return bits
}

func (p *peer) ask(answer []byte, words ...any) {
	for i, word := range words {
		if i > 0 {
			p.requests.WriteByte(' ')
		}
		switch word := word.(type) {
		case string:
			p.requests.WriteString(word)
		case int:
			p.requests.WriteString(strconv.Itoa(word))
		case []byte:
			if len(word) == 0 {
				p.requests.WriteByte('-')
			}
			p.requests.WriteString(hex.EncodeToString(word))
		}
	}
	p.requests.WriteByte('\n')
	if answer == nil {
		p.answers.WriteString("error\n")
	} else {
		p.answers.WriteString(hex.EncodeToString(answer) + "\n")
	}
}

func must[T any](value T, err error) T {
	if err != nil {
		panic(err)
	}
	return value
}

func (p *peer) hashes() {
	for _, h := range hashes {
		text := p.bytes(4096)
		d := h.new()
		d.Write(text)
		p.ask(d.Sum(nil), "hash", h.name, text)

		key := p.bytes(512)
		m := hmac.New(h.new, key)
		m.Write(text)
		p.ask(m.Sum(nil), "hmac", h.name, key, text)

		salt, info, size := p.bytes(256), p.bytes(256), p.IntN(255*d.Size()+1)
		p.ask(must(hkdf.Key(h.new, key, salt, string(info), size)), "hkdf", h.name, key, salt, info, size)
	}
	for i, shake := range []*sha3.SHAKE{sha3.NewSHAKE128(), sha3.NewSHAKE256()} {
		name := []string{"128", "256"}[i]
		text, out := p.bytes(1024), make([]byte, p.IntN(1024))
		shake.Write(text)
		shake.Read(out)
		p.ask(out, "shake", name, text, len(out))
	}
}

func (p *peer) ciphers() {
	key, nonce, text, beside := p.exactly(32), p.exactly(12), p.bytes(4096), p.bytes(256)
	sealed := must(chacha20poly1305.New(key)).Seal([]byte{}, nonce, text, beside)
	p.ask(sealed, "seal", "chacha20poly1305", key, nonce, text, beside)
	at := len(text)
	p.ask(text, "open", "chacha20poly1305", key, nonce, sealed[:at], beside, sealed[at:])
	sealed[p.IntN(len(sealed))] ^= 1 << p.IntN(8)
	p.ask(nil, "open", "chacha20poly1305", key, nonce, sealed[:at], beside, sealed[at:])
}

func main() {
	seed := must(strconv.ParseUint(os.Args[1], 10, 64))
	rounds := must(strconv.Atoi(os.Args[2]))
	requests, answers := must(os.Create(os.Args[3])), must(os.Create(os.Args[4]))
	p := &peer{rand.New(rand.NewPCG(seed, 0)), bufio.NewWriter(requests), bufio.NewWriter(answers)}
	for range rounds {
		p.hashes()
		p.ciphers()
	}
	if err := p.requests.Flush(); err != nil {
		panic(err)
	}
	if err := p.answers.Flush(); err != nil {
		panic(err)
	}
	fmt.Printf("seed %d, %d rounds\n", seed, rounds)
}

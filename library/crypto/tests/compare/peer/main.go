// Writes requests as `library/crypto/tests/compare/ours` reads them, and beside them what Go answers.
package main

import (
	"bufio"
	"crypto"
	"crypto/aes"
	"crypto/cipher"
	"crypto/ecdh"
	"crypto/ecdsa"
	"crypto/ed25519"
	"crypto/elliptic"
	"crypto/hkdf"
	"crypto/hmac"
	_ "crypto/md5"
	"crypto/mlkem"
	"crypto/mlkem/mlkemtest"
	"crypto/rsa"
	_ "crypto/sha1"
	_ "crypto/sha256"
	"crypto/sha3"
	_ "crypto/sha512"
	"crypto/x509"
	"encoding/binary"
	"encoding/hex"
	"fmt"
	"math/big"
	"math/rand/v2"
	"os"
	"strconv"

	"golang.org/x/crypto/chacha20poly1305"
)

var hashes = []struct {
	name string
	id   crypto.Hash
}{
	{"md5", crypto.MD5}, {"sha1", crypto.SHA1}, {"sha224", crypto.SHA224}, {"sha256", crypto.SHA256}, {"sha384", crypto.SHA384},
	{"sha512", crypto.SHA512}, {"sha512_224", crypto.SHA512_224}, {"sha512_256", crypto.SHA512_256},
	{"sha3_224", crypto.SHA3_224}, {"sha3_256", crypto.SHA3_256}, {"sha3_384", crypto.SHA3_384}, {"sha3_512", crypto.SHA3_512},
}

type peer struct {
	*rand.Rand
	salts             *rand.ChaCha8
	requests, answers *bufio.Writer
	rsaKeys           []*rsa.PrivateKey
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
		d := h.id.New()
		d.Write(text)
		p.ask(d.Sum(nil), "hash", h.name, text)

		key := p.bytes(512)
		m := hmac.New(h.id.New, key)
		m.Write(text)
		p.ask(m.Sum(nil), "hmac", h.name, key, text)

		salt, info, size := p.bytes(256), p.bytes(256), p.IntN(255*d.Size()+1)
		p.ask(must(hkdf.Key(h.id.New, key, salt, string(info), size)), "hkdf", h.name, key, salt, info, size)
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
	key := p.exactly(32)
	p.cipher("chacha20poly1305", must(chacha20poly1305.New(key)), key)
	p.cipher("aes_256_gcm", must(cipher.NewGCM(must(aes.NewCipher(key)))), key)
	key = key[:16]
	p.cipher("aes_128_gcm", must(cipher.NewGCM(must(aes.NewCipher(key)))), key)
}

func (p *peer) cipher(name string, c cipher.AEAD, key []byte) {
	nonce, text, beside := p.exactly(12), p.bytes(4096), p.bytes(256)
	sealed := c.Seal([]byte{}, nonce, text, beside)
	p.ask(sealed, "seal", name, key, nonce, text, beside)
	at := len(text)
	p.ask(text, "open", name, key, nonce, sealed[:at], beside, sealed[at:])
	sealed[p.IntN(len(sealed))] ^= 1 << p.IntN(8)
	p.ask(nil, "open", name, key, nonce, sealed[:at], beside, sealed[at:])
}

// changed gives the bytes with one bit of them another.
func (p *peer) changed(b []byte) []byte {
	b = append([]byte{}, b...)
	b[p.IntN(len(b))] ^= 1 << p.IntN(8)
	return b
}

func (p *peer) agreements() {
	for i, curve := range []ecdh.Curve{ecdh.X25519(), ecdh.P256(), ecdh.P384()} {
		name := []string{"x25519", "p256", "p384"}[i]
		size := []int{32, 32, 48}[i]
		scalar := p.exactly(size)
		key, err := curve.NewPrivateKey(scalar)
		if err != nil {
			p.ask(nil, "ecdh_public", name, scalar)
			continue
		}
		p.ask(key.PublicKey().Bytes(), "ecdh_public", name, scalar)

		other := must(curve.NewPrivateKey(append([]byte{0x55}, p.exactly(size-1)...))).PublicKey().Bytes()
		p.ask(must(key.ECDH(must(curve.NewPublicKey(other)))), "ecdh", name, scalar, other)
		other = p.changed(other)
		if public, err := curve.NewPublicKey(other); err != nil {
			p.ask(nil, "ecdh", name, scalar, other)
		} else {
			p.ask(must(key.ECDH(public)), "ecdh", name, scalar, other)
		}
	}

	seed, m := p.exactly(64), p.exactly(32)
	key := must(mlkem.NewDecapsulationKey768(seed))
	public := key.EncapsulationKey().Bytes()
	p.ask(public, "mlkem_key", seed)
	shared, sealed, err := mlkemtest.Encapsulate768(key.EncapsulationKey(), m)
	if err != nil {
		panic(err)
	}
	p.ask(append(append([]byte{}, shared...), sealed...), "mlkem_seal", public, m)
	p.ask(must(key.Decapsulate(sealed)), "mlkem_open", seed, sealed)
	sealed = p.changed(sealed)
	p.ask(must(key.Decapsulate(sealed)), "mlkem_open", seed, sealed)
	public = p.changed(public)
	if key, err := mlkem.NewEncapsulationKey768(public); err != nil {
		p.ask(nil, "mlkem_seal", public, m)
	} else {
		shared, sealed, _ := mlkemtest.Encapsulate768(key, m)
		p.ask(append(append([]byte{}, shared...), sealed...), "mlkem_seal", public, m)
	}
}

func truth(isSo bool) []byte {
	if isSo {
		return []byte{1}
	}
	return []byte{0}
}

// signed is a text, one of the hashes that a signature may be of, and what that makes of the text.
type signed struct {
	name         string
	id           crypto.Hash
	text, digest []byte
}

func (p *peer) signed() signed {
	hash := hashes[2+p.IntN(len(hashes)-2)]
	text := p.bytes(1024)
	h := hash.id.New()
	h.Write(text)
	return signed{hash.name, hash.id, text, h.Sum(nil)}
}

func (p *peer) signatures() {
	of := p.signed()
	text := of.text
	for i, curve := range []elliptic.Curve{elliptic.P256(), elliptic.P384()} {
		name := []string{"p256", "p384"}[i]
		scalar := p.exactly(curve.Params().BitSize / 8)
		key, err := ecdsa.ParseRawPrivateKey(curve, scalar)
		if err != nil {
			p.ask(nil, "ecdsa_sign", of.name, name, scalar, text)
			continue
		}
		public := must(key.PublicKey.Bytes())
		signature := must(key.Sign(nil, of.digest, of.id))
		p.ask(append(append([]byte{}, public...), signature...), "ecdsa_sign", of.name, name, scalar, text)
		p.ask(truth(true), "ecdsa_verify", of.name, name, public, text, signature)
		signature = p.changed(signature)
		is := ecdsa.VerifyASN1(&key.PublicKey, of.digest, signature)
		p.ask(truth(is), "ecdsa_verify", of.name, name, public, text, signature)
	}

	seed := p.exactly(32)
	key := ed25519.NewKeyFromSeed(seed)
	public := key.Public().(ed25519.PublicKey)
	signature := ed25519.Sign(key, text)
	p.ask(append(append([]byte{}, public...), signature...), "ed25519_sign", seed, text)
	p.ask(truth(true), "ed25519_verify", []byte(public), text, signature)
	signature = p.changed(signature)
	p.ask(truth(ed25519.Verify(public, text, signature)), "ed25519_verify", []byte(public), text, signature)

	p.rsaSignatures(p.rsaKeys[p.IntN(len(p.rsaKeys))], of)
}

func (p *peer) rsaSignatures(pair *rsa.PrivateKey, of signed) {
	text := of.text
	der := x509.MarshalPKCS1PublicKey(&pair.PublicKey)
	signature := must(rsa.SignPKCS1v15(nil, pair, of.id, of.digest))
	p.ask(signature, "rsa_sign", of.name, x509.MarshalPKCS1PrivateKey(pair), text)
	p.ask(truth(true), "rsa_verify", of.name, der, text, signature)
	signature = p.changed(signature)
	is := rsa.VerifyPKCS1v15(&pair.PublicKey, of.id, of.digest, signature) == nil
	p.ask(truth(is), "rsa_verify", of.name, der, text, signature)
	options := &rsa.PSSOptions{SaltLength: rsa.PSSSaltLengthEqualsHash}
	signature = must(rsa.SignPSS(p.salts, pair, of.id, of.digest, options))
	p.ask(truth(true), "rsa_pss_verify", of.name, der, text, signature)
	signature = p.changed(signature)
	is = rsa.VerifyPSS(&pair.PublicKey, of.id, of.digest, signature, options) == nil
	p.ask(truth(is), "rsa_pss_verify", of.name, der, text, signature)
}

func (p *peer) prime(bits int) *big.Int {
	for {
		b := make([]byte, bits/8)
		for i := range b {
			b[i] = byte(p.Uint32())
		}
		b[0] |= 0xc0
		b[len(b)-1] |= 1
		if n := new(big.Int).SetBytes(b); n.ProbablyPrime(20) {
			return n
		}
	}
}

// rsaKey is made here, as `rsa.GenerateKey` takes no numbers of a seed.
func (p *peer) rsaKey(bits int) *rsa.PrivateKey {
	for {
		if key := rsaKeyOf(p.prime(bits/2), p.prime(bits/2)); key != nil {
			return key
		}
	}
}

// rsaKeyOf is nil where no key of these primes has the exponent that all use.
func rsaKeyOf(a, b *big.Int) *rsa.PrivateKey {
	one := big.NewInt(1)
	key := &rsa.PrivateKey{PublicKey: rsa.PublicKey{N: new(big.Int).Mul(a, b), E: 65537}, Primes: []*big.Int{a, b}}
	order := new(big.Int).Mul(new(big.Int).Sub(a, one), new(big.Int).Sub(b, one))
	if key.D = new(big.Int).ModInverse(big.NewInt(int64(key.E)), order); key.D == nil {
		return nil
	}
	key.Precompute()
	return key
}

func number(digits string) *big.Int {
	n, isOne := new(big.Int).SetString(digits, 16)
	if !isOne {
		panic(digits)
	}
	return n
}

func main() {
	seed := must(strconv.ParseUint(os.Args[1], 10, 64))
	rounds := must(strconv.Atoi(os.Args[2]))
	requests, answers := must(os.Create(os.Args[3])), must(os.Create(os.Args[4]))
	var saltSeed [32]byte
	binary.LittleEndian.PutUint64(saltSeed[:], seed)
	salts := rand.NewChaCha8(saltSeed)
	p := &peer{rand.New(rand.NewPCG(seed, 0)), salts, bufio.NewWriter(requests), bufio.NewWriter(answers), nil}
	for _, bits := range []int{2048, 2048, 3072, 4096} {
		p.rsaKeys = append(p.rsaKeys, p.rsaKey(bits))
	}
	p.rsaSignatures(rsaKeyOf(number(longPrime1), number(longPrime2)), p.signed())
	for range rounds {
		p.hashes()
		p.ciphers()
		p.agreements()
		p.signatures()
	}
	if err := p.requests.Flush(); err != nil {
		panic(err)
	}
	if err := p.answers.Flush(); err != nil {
		panic(err)
	}
	fmt.Printf("seed %d, %d rounds\n", seed, rounds)
}

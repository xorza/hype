// Speaks TLS by Go's crypto/tls, for library/tls/tests/connect.py. As a server it prints its port, and gives those who connect, one after the
// other, back what they send. With -connect it is a client, which sends its input to that port and prints what comes back.
package main

import (
	"bytes"
	"crypto/tls"
	"crypto/x509"
	"flag"
	"fmt"
	"io"
	"log"
	"net"
	"os"
	"time"
)

var groups = map[string]tls.CurveID{
	"X25519MLKEM768": tls.X25519MLKEM768, "X25519": tls.X25519, "P-256": tls.CurveP256, "P-384": tls.CurveP384,
}

func main() {
	log.SetFlags(0)
	port := flag.String("connect", "", "the port to connect to, as a client")
	count := flag.Int("count", 1, "how many connections there are, one after the other")
	certificate := flag.String("cert", "", "the certificate of this end")
	key := flag.String("key", "", "its key")
	authority := flag.String("trusted", "", "whom this end trusts: a server asks for a certificate then")
	name := flag.String("name", "", "the name that a client asks for")
	group := flag.String("group", "", "the one group that it takes")
	protocol := flag.String("protocol", "", "the protocol that it speaks")
	asks := flag.Bool("asks", false, "asks the client for a certificate, which need not come")
	old := flag.Bool("tls1_2", false, "speaks TLS 1.2 alone, and else 1.3 alone")
	cuts := flag.Bool("cuts", false, "ends the connection with no word of it")
	flag.Parse()

	config := &tls.Config{MinVersion: tls.VersionTLS13, ServerName: *name}
	if *old {
		config.MinVersion = tls.VersionTLS12
		config.MaxVersion = tls.VersionTLS12
	}
	if *certificate != "" {
		pair, err := tls.LoadX509KeyPair(*certificate, *key)
		check(err)
		config.Certificates = []tls.Certificate{pair}
	}
	if *group != "" {
		config.CurvePreferences = []tls.CurveID{groups[*group]}
	}
	if *protocol != "" {
		config.NextProtos = []string{*protocol}
	}
	if *asks {
		config.ClientAuth = tls.RequestClientCert
	}
	if *authority != "" {
		text, err := os.ReadFile(*authority)
		check(err)
		trusted := x509.NewCertPool()
		trusted.AppendCertsFromPEM(text)
		config.RootCAs = trusted
		config.ClientCAs = trusted
		config.ClientAuth = tls.RequireAndVerifyClientCert
	}
	if *port != "" {
		config.ClientSessionCache = tls.NewLRUClientSessionCache(1)
		input, err := io.ReadAll(os.Stdin)
		check(err)
		for range *count {
			ask(*port, config, input)
		}
		return
	}

	listener, err := net.Listen("tcp4", "127.0.0.1:0")
	check(err)
	fmt.Println(listener.Addr().(*net.TCPAddr).Port)
	for range *count {
		tcp, err := listener.Accept()
		check(err)
		check(tcp.SetDeadline(time.Now().Add(20 * time.Second)))
		server := tls.Server(tcp, config)
		check(server.Handshake())
		_, err = io.Copy(server, server)
		check(err)
		if *cuts {
			check(tcp.Close())
		} else {
			check(server.Close())
		}
	}
}

func ask(port string, config *tls.Config, input []byte) {
	tcp, err := net.Dial("tcp4", "127.0.0.1:"+port)
	check(err)
	check(tcp.SetDeadline(time.Now().Add(20 * time.Second)))
	client := tls.Client(tcp, config)
	check(client.Handshake())
	go func() {
		_, err := io.Copy(client, bytes.NewReader(input))
		check(err)
	}()
	_, err = io.Copy(os.Stdout, client)
	check(err)
	check(client.Close())
}

func check(err error) {
	if err != nil {
		log.Fatal(err)
	}
}

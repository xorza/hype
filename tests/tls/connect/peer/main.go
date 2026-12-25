// Speaks TLS by Go's crypto/tls as a server, for tests/tls/connect.py: it prints its port, and gives one client back what that sends.
package main

import (
	"crypto/tls"
	"flag"
	"fmt"
	"io"
	"log"
	"net"
	"time"
)

var groups = map[string]tls.CurveID{
	"X25519MLKEM768": tls.X25519MLKEM768, "X25519": tls.X25519, "P-256": tls.CurveP256, "P-384": tls.CurveP384,
}

func main() {
	log.SetFlags(0)
	certificate := flag.String("cert", "", "the server's certificate")
	key := flag.String("key", "", "its key")
	group := flag.String("group", "", "the one group that it takes")
	protocol := flag.String("protocol", "", "the protocol that it speaks")
	asks := flag.Bool("asks", false, "asks the client for a certificate, which need not come")
	cuts := flag.Bool("cuts", false, "ends the connection with no word of it")
	flag.Parse()

	pair, err := tls.LoadX509KeyPair(*certificate, *key)
	check(err)
	config := &tls.Config{Certificates: []tls.Certificate{pair}, MinVersion: tls.VersionTLS13}
	if *group != "" {
		config.CurvePreferences = []tls.CurveID{groups[*group]}
	}
	if *protocol != "" {
		config.NextProtos = []string{*protocol}
	}
	if *asks {
		config.ClientAuth = tls.RequestClientCert
	}

	listener, err := net.Listen("tcp4", "127.0.0.1:0")
	check(err)
	fmt.Println(listener.Addr().(*net.TCPAddr).Port)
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

func check(err error) {
	if err != nil {
		log.Fatal(err)
	}
}

// Speaks HTTP by Go's net/http, for library/http/tests/connect.py: `peer client` and `peer server` take the arguments of the programs in
// client/ and server/, and do and print the same. By TLS it speaks the version that the variable HTTP_VERSION names, 1 or 2, and no other.
package main

import (
	"bytes"
	"compress/gzip"
	"context"
	"crypto/tls"
	"crypto/x509"
	"fmt"
	"io"
	"log"
	"net"
	"net/http"
	"os"
	"os/signal"
	"strconv"
	"strings"
	"sync"
	"syscall"
	"time"
)

func main() {
	log.SetFlags(0)
	switch os.Args[1] {
	case "client":
		ask(os.Args[2:])
	case "server":
		answer(os.Args[2:])
	}
}

func ask(args []string) {
	config := &tls.Config{RootCAs: trusted(args[0])}
	if args[1] != "" {
		config.Certificates = []tls.Certificate{pair(args[1], args[2])}
	}
	// The last is got between the head of an answer and its body.
	way, method, url, beside := args[3], args[6], args[7], args[8]
	count, err := strconv.Atoi(args[4])
	check(err)
	atOnce, err := strconv.Atoi(args[5])
	check(err)
	input, err := io.ReadAll(os.Stdin)
	check(err)
	transport := &http.Transport{
		TLSClientConfig:     config,
		MaxIdleConnsPerHost: atOnce,
		MaxConnsPerHost:     atOnce,
		ForceAttemptHTTP2:   version() == 2,
	}
	client := &http.Client{Timeout: 20 * time.Second, Transport: transport}
	places := make(chan struct{}, atOnce)
	var all sync.WaitGroup
	var turn sync.Mutex
	tell := func(response *http.Response) {
		var body []byte
		piece := make([]byte, 32<<10)
		for {
			count, err := response.Body.Read(piece)
			body = append(body, piece[:count]...)
			if err == io.EOF {
				break
			}
			check(err)
		}
		check(response.Body.Close())
		sum := response.Trailer.Get("sum")
		if sum == "" {
			sum = "-"
		}
		turn.Lock()
		defer turn.Unlock()
		_, err := fmt.Printf("%d %s\n%s\n", response.StatusCode, sum, body)
		check(err)
	}
	for range count {
		places <- struct{}{}
		all.Go(func() {
			defer func() { <-places }()
			request, err := http.NewRequest(method, url, bytes.NewReader(input))
			check(err)
			if way == "unknown" {
				request.ContentLength = -1
			}
			response, err := client.Do(request)
			check(err)
			checkVersion(response.TLS, response.ProtoMajor)
			if beside != "" {
				other, err := client.Get(beside)
				check(err)
				tell(other)
			}
			tell(response)
		})
	}
	all.Wait()
}

func answer(args []string) {
	mux := http.NewServeMux()
	mux.HandleFunc("/", func(w http.ResponseWriter, _ *http.Request) { w.WriteHeader(http.StatusNotFound) })
	mux.HandleFunc("/hello", func(w http.ResponseWriter, _ *http.Request) {
		_, err := io.WriteString(w, "hello\n")
		check(err)
	})
	mux.Handle("/redirect", http.RedirectHandler("/hello", http.StatusFound))
	mux.HandleFunc("/who", func(w http.ResponseWriter, r *http.Request) {
		_, port, err := net.SplitHostPort(r.RemoteAddr)
		check(err)
		count := 0
		if r.TLS != nil {
			count = len(r.TLS.PeerCertificates)
		}
		_, err = fmt.Fprintf(w, "%s %d\n", port, count)
		check(err)
	})
	mux.HandleFunc("/back", func(w http.ResponseWriter, r *http.Request) {
		body, err := io.ReadAll(r.Body)
		check(err)
		_, err = w.Write(body)
		check(err)
	})
	mux.HandleFunc("/packed", func(w http.ResponseWriter, r *http.Request) {
		if !strings.Contains(r.Header.Get("accept-encoding"), "gzip") {
			w.WriteHeader(http.StatusNotAcceptable)
			return
		}
		w.Header().Set("content-encoding", "gzip")
		packed := gzip.NewWriter(w)
		writeNumbers(packed)
		check(packed.Close())
	})
	mux.HandleFunc("/long", func(w http.ResponseWriter, _ *http.Request) { writeNumbers(w) })
	mux.HandleFunc("/echo", func(w http.ResponseWriter, r *http.Request) {
		check(http.NewResponseController(w).EnableFullDuplex())
		w.Header().Set("trailer", "sum")
		sum, err := io.Copy(w, r.Body)
		check(err)
		w.Header().Set("sum", strconv.FormatInt(sum, 10))
	})

	listener, err := net.Listen("tcp4", "127.0.0.1:0")
	check(err)
	fmt.Println(listener.Addr().(*net.TCPAddr).Port)
	checked := http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		checkVersion(r.TLS, r.ProtoMajor)
		mux.ServeHTTP(w, r)
	})
	server := &http.Server{Handler: checked, ReadTimeout: 20 * time.Second}
	if version() == 1 {
		server.TLSNextProto = map[string]func(*http.Server, *tls.Conn, http.Handler){}
	}
	go func() {
		stop := make(chan os.Signal, 1)
		signal.Notify(stop, syscall.SIGTERM)
		<-stop
		check(server.Shutdown(context.Background()))
	}()
	if args[0] == "" {
		err = server.Serve(listener)
	} else {
		server.TLSConfig = &tls.Config{Certificates: []tls.Certificate{pair(args[0], args[1])}}
		if args[2] != "" {
			server.TLSConfig.ClientCAs = trusted(args[2])
			server.TLSConfig.ClientAuth = tls.RequireAndVerifyClientCert
		}
		err = server.ServeTLS(listener, "", "")
	}
	if err != http.ErrServerClosed {
		log.Fatal(err)
	}
}

func writeNumbers(to io.Writer) {
	for number := range 400_000 {
		_, err := fmt.Fprintf(to, "%07d\n", number)
		check(err)
	}
}

func version() int {
	version, err := strconv.Atoi(os.Getenv("HTTP_VERSION"))
	check(err)
	return version
}

func checkVersion(over *tls.ConnectionState, major int) {
	if over != nil && major != version() {
		log.Fatalf("HTTP/%d is spoken", major)
	}
}

// Trusts the authority of a certificate in DER.
func trusted(path string) *x509.CertPool {
	der, err := os.ReadFile(path)
	check(err)
	certificate, err := x509.ParseCertificate(der)
	check(err)
	pool := x509.NewCertPool()
	pool.AddCert(certificate)
	return pool
}

func pair(certificate, key string) tls.Certificate {
	both, err := tls.LoadX509KeyPair(certificate, key)
	check(err)
	return both
}

func check(err error) {
	if err != nil {
		log.Fatal(err)
	}
}

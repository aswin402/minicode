#![allow(clippy::all, unused)]

use crate::tools::minikit::stacks::layers;
use crate::tools::minikit::stacks::{Stack, StackFile};

/// Zero-dependency Go HTTP API using Go 1.24 stdlib `net/http` routing, `log/slog`, and graceful shutdown.
pub fn go_api() -> Stack {
    Stack {
        hooks: vec![],
        name: "go-api".into(),
        runtime: "go".into(),
        description: "Zero-dependency Go 1.24 HTTP API (stdlib net/http routing, slog, graceful shutdown & httptest)".into(),
        packages: vec![],
        dev_packages: vec![],
        transitive_packages: vec![],
        files: vec![
            StackFile {
                path: "go.mod".into(),
                content: "module example.com/{{project_slug}}\n\ngo 1.24\n".into(),
                binary_content: None,
            },
            StackFile {
                path: "cmd/server/main.go".into(),
                content: r##"package main

import (
	"context"
	"encoding/json"
	"errors"
	"log/slog"
	"net/http"
	"os"
	"os/signal"
	"syscall"
	"time"
)

type healthPayload struct {
	Status  string `json:"status"`
	Service string `json:"service"`
}

func newMux() *http.ServeMux {
	mux := http.NewServeMux()
	mux.HandleFunc("GET /health", func(w http.ResponseWriter, _ *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		_ = json.NewEncoder(w).Encode(healthPayload{
			Status:  "ok",
			Service: "{{project_slug}}",
		})
	})
	return mux
}

func main() {
	logger := slog.New(slog.NewJSONHandler(os.Stdout, nil))
	port := os.Getenv("PORT")
	if port == "" {
		port = "8080"
	}

	srv := &http.Server{
		Addr:              ":" + port,
		Handler:           newMux(),
		ReadHeaderTimeout: 5 * time.Second,
	}

	go func() {
		logger.Info("server listening", "addr", srv.Addr)
		if err := srv.ListenAndServe(); err != nil && !errors.Is(err, http.ErrServerClosed) {
			logger.Error("server crashed", "error", err)
			os.Exit(1)
		}
	}()

	stop := make(chan os.Signal, 1)
	signal.Notify(stop, syscall.SIGINT, syscall.SIGTERM)
	<-stop

	ctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
	defer cancel()
	_ = srv.Shutdown(ctx)
	logger.Info("server stopped cleanly")
}
"##
                .into(),
                binary_content: None,
            },
            StackFile {
                path: "cmd/server/main_test.go".into(),
                content: r##"package main

import (
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"testing"
)

func TestHealthEndpoint(t *testing.T) {
	req := httptest.NewRequest(http.MethodGet, "/health", nil)
	rec := httptest.NewRecorder()

	newMux().ServeHTTP(rec, req)

	if rec.Code != http.StatusOK {
		t.Fatalf("expected status 200, got %d", rec.Code)
	}
	var body healthPayload
	if err := json.NewDecoder(rec.Body).Decode(&body); err != nil {
		t.Fatalf("failed to decode JSON: %v", err)
	}
	if body.Status != "ok" {
		t.Fatalf("expected status 'ok', got %q", body.Status)
	}
}
"##
                .into(),
                binary_content: None,
            },
            layers::standard_justfile(
                "go run ./cmd/server",
                "go vet ./...",
                "gofmt -w .",
                "go vet ./...",
                "go test -v ./...",
                "go build -o bin/server ./cmd/server",
            ),
            StackFile {
                path: ".gitignore".into(),
                content: "bin/\n*.exe\n.env\n".into(),
                binary_content: None,
            },
        ],
    }
}

/// High-throughput Go REST API built with Fiber v2.
pub fn go_fiber() -> Stack {
    Stack {
        hooks: vec![],
        name: "go-fiber".into(),
        runtime: "go".into(),
        description: "Go Fiber v2 high-performance HTTP API with structured logging & tests".into(),
        packages: vec!["github.com/gofiber/fiber/v2".into()],
        dev_packages: vec![],
        transitive_packages: vec![],
        files: vec![
            StackFile {
                path: "go.mod".into(),
                content: "module example.com/{{project_slug}}\n\ngo 1.24\n\nrequire github.com/gofiber/fiber/v2 {{pkg:github.com/gofiber/fiber/v2}}\n".into(),
                binary_content: None,
            },
            StackFile {
                path: "main.go".into(),
                content: r##"package main

import (
	"log"
	"os"

	"github.com/gofiber/fiber/v2"
	"github.com/gofiber/fiber/v2/middleware/logger"
	"github.com/gofiber/fiber/v2/middleware/recover"
)

func setupApp() *fiber.App {
	app := fiber.New(fiber.Config{
		AppName: "{{project_name}}",
	})
	app.Use(recover.New())
	app.Use(logger.New())

	app.Get("/health", func(c *fiber.Ctx) error {
		return c.JSON(fiber.Map{
			"status":  "ok",
			"service": "{{project_slug}}",
		})
	})

	return app
}

func main() {
	port := os.Getenv("PORT")
	if port == "" {
		port = "8080"
	}
	if err := setupApp().Listen(":" + port); err != nil {
		log.Fatal(err)
	}
}
"##
                .into(),
                binary_content: None,
            },
            StackFile {
                path: "main_test.go".into(),
                content: r##"package main

import (
	"net/http"
	"net/http/httptest"
	"testing"
)

func TestFiberHealth(t *testing.T) {
	app := setupApp()
	req := httptest.NewRequest(http.MethodGet, "/health", nil)
	resp, err := app.Test(req)
	if err != nil {
		t.Fatalf("request failed: %v", err)
	}
	if resp.StatusCode != http.StatusOK {
		t.Fatalf("expected 200, got %d", resp.StatusCode)
	}
}
"##
                .into(),
                binary_content: None,
            },
            layers::standard_justfile(
                "go run .",
                "go vet ./...",
                "gofmt -w .",
                "go vet ./...",
                "go test -v ./...",
                "go build -o bin/app .",
            ),
            StackFile {
                path: ".gitignore".into(),
                content: "bin/\n*.exe\n.env\n".into(),
                binary_content: None,
            },
        ],
    }
}

/// Go CLI application scaffolded with Cobra and unit tests.
pub fn go_cli() -> Stack {
    Stack {
        hooks: vec![],
        name: "go-cli".into(),
        runtime: "go".into(),
        description: "Go CLI application with Cobra subcommands and tests".into(),
        packages: vec!["github.com/spf13/cobra".into()],
        dev_packages: vec![],
        transitive_packages: vec![],
        files: vec![
            StackFile {
                path: "go.mod".into(),
                content: "module example.com/{{project_slug}}\n\ngo 1.24\n\nrequire github.com/spf13/cobra {{pkg:github.com/spf13/cobra}}\n".into(),
                binary_content: None,
            },
            StackFile {
                path: "main.go".into(),
                content: r##"package main

import (
	"fmt"
	"os"

	"github.com/spf13/cobra"
)

func formatGreeting(name string) string {
	if name == "" {
		name = "World"
	}
	return fmt.Sprintf("Hello, %s!", name)
}

func newRootCmd() *cobra.Command {
	var name string
	cmd := &cobra.Command{
		Use:   "{{project_slug}}",
		Short: "{{project_name}} CLI",
		Run: func(cmd *cobra.Command, _ []string) {
			fmt.Fprintln(cmd.OutOrStdout(), formatGreeting(name))
		},
	}
	cmd.Flags().StringVarP(&name, "name", "n", "", "Name to greet")
	return cmd
}

func main() {
	if err := newRootCmd().Execute(); err != nil {
		os.Exit(1)
	}
}
"##
                .into(),
                binary_content: None,
            },
            StackFile {
                path: "main_test.go".into(),
                content: r##"package main

import (
	"bytes"
	"strings"
	"testing"
)

func TestRootCommand(t *testing.T) {
	cmd := newRootCmd()
	var buf bytes.Buffer
	cmd.SetOut(&buf)
	cmd.SetArgs([]string{"--name", "MiniKit"})
	if err := cmd.Execute(); err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
	if !strings.Contains(buf.String(), "Hello, MiniKit!") {
		t.Fatalf("unexpected output: %q", buf.String())
	}
}
"##
                .into(),
                binary_content: None,
            },
            layers::standard_justfile(
                "go run . --name Developer",
                "go vet ./...",
                "gofmt -w .",
                "go vet ./...",
                "go test -v ./...",
                "go build -o bin/{{project_slug}} .",
            ),
            StackFile {
                path: ".gitignore".into(),
                content: "bin/\n*.exe\n.env\n".into(),
                binary_content: None,
            },
        ],
    }
}

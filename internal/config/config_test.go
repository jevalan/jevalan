package config

import (
	"os"
	"path/filepath"
	"testing"
)

func TestLoadFromFileAndEnv(t *testing.T) {
	dir := t.TempDir()
	path := filepath.Join(dir, "config.yaml")
	body := "server:\n  addr: \"127.0.0.1:9999\"\nengine:\n  jev: {url: \"http://jev:1\", timeout_ms: 100}\n  laya: {url: \"http://laya:2\", timeout_ms: 200}\n"
	if err := os.WriteFile(path, []byte(body), 0o600); err != nil {
		t.Fatal(err)
	}
	t.Setenv("JEVALON_JEV_URL", "http://envjev:1")

	cfg, err := Load(path)
	if err != nil {
		t.Fatal(err)
	}
	if cfg.Server.Addr != "127.0.0.1:9999" {
		t.Fatalf("addr = %q", cfg.Server.Addr)
	}
	if cfg.Engine.Jev.URL != "http://envjev:1" {
		t.Fatalf("env override failed: %q", cfg.Engine.Jev.URL)
	}
	if cfg.Engine.Laya.TimeoutMS != 200 {
		t.Fatalf("laya timeout = %d", cfg.Engine.Laya.TimeoutMS)
	}
}

func TestValidateRequiresEngineURLs(t *testing.T) {
	cfg := Defaults()
	if err := cfg.Validate(); err == nil {
		t.Fatal("expected error for empty engine urls")
	}
	cfg.Engine.Jev.URL = "http://jev"
	cfg.Engine.Laya.URL = "http://laya"
	if err := cfg.Validate(); err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
}

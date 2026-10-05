package config

import (
	"fmt"
	"os"

	"gopkg.in/yaml.v3"
)

type Engine struct {
	URL       string `yaml:"url"`
	TimeoutMS int    `yaml:"timeout_ms"`
}

type Engines struct {
	Jev  Engine `yaml:"jev"`
	Laya Engine `yaml:"laya"`
}

type Hooks struct {
	Order               []string `yaml:"order"`
	ConfidenceThreshold float64  `yaml:"confidence_threshold"`
	TimeoutMS           int      `yaml:"timeout_ms"`
}

type Server struct {
	Addr string `yaml:"addr"`
}

type Log struct {
	Level string `yaml:"level"`
}

type Config struct {
	Server Server  `yaml:"server"`
	Engine Engines `yaml:"engine"`
	Hooks  Hooks   `yaml:"hooks"`
	Log    Log     `yaml:"log"`
	Token  string  `yaml:"token"`
}

func Defaults() Config {
	return Config{
		Server: Server{Addr: "127.0.0.1:8080"},
		Engine: Engines{
			Jev:  Engine{TimeoutMS: 800},
			Laya: Engine{TimeoutMS: 800},
		},
		Hooks: Hooks{
			Order:               []string{"is-malicious", "jev-skill-router", "jev-belay"},
			ConfidenceThreshold: 0.7,
			TimeoutMS:           500,
		},
		Log: Log{Level: "info"},
	}
}

func Load(path string) (Config, error) {
	cfg := Defaults()
	if path != "" {
		data, err := os.ReadFile(path)
		if err != nil {
			return cfg, fmt.Errorf("read config: %w", err)
		}
		if err := yaml.Unmarshal(data, &cfg); err != nil {
			return cfg, fmt.Errorf("parse config: %w", err)
		}
	}
	applyEnv(&cfg)
	return cfg, nil
}

func applyEnv(cfg *Config) {
	if v := os.Getenv("JEVALON_ADDR"); v != "" {
		cfg.Server.Addr = v
	}
	if v := os.Getenv("JEVALON_TOKEN"); v != "" {
		cfg.Token = v
	}
	if v := os.Getenv("JEVALON_JEV_URL"); v != "" {
		cfg.Engine.Jev.URL = v
	}
	if v := os.Getenv("JEVALON_LAYA_URL"); v != "" {
		cfg.Engine.Laya.URL = v
	}
}

func (c Config) Validate() error {
	if c.Engine.Jev.URL == "" || c.Engine.Laya.URL == "" {
		return fmt.Errorf("engine.jev.url and engine.laya.url are required")
	}
	return nil
}

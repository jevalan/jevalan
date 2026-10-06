package events

import (
	"encoding/json"
	"time"

	"github.com/oklog/ulid/v2"
)

const SchemaVersion = 1

type EventType string

const (
	RequestReceived EventType = "REQUEST_RECEIVED"
	HookStart       EventType = "HOOK_START"
	Routed          EventType = "ROUTED"
	ConfidenceScore EventType = "CONFIDENCE_SCORE"
	HookEnd         EventType = "HOOK_END"
	DecisionMade    EventType = "DECISION_MADE"
	EngineRequest   EventType = "ENGINE_REQUEST"
	EngineResponse  EventType = "ENGINE_RESPONSE"
	Error           EventType = "ERROR"
	Lagged          EventType = "LAGGED"
)

func (t EventType) Valid() bool {
	switch t {
	case RequestReceived, HookStart, Routed, ConfidenceScore, HookEnd, DecisionMade, EngineRequest, EngineResponse, Error, Lagged:
		return true
	default:
		return false
	}
}

type Event struct {
	V       int             `json:"v"`
	ID      string          `json:"id"`
	TS      time.Time       `json:"ts"`
	TraceID string          `json:"trace_id"`
	Seq     uint64          `json:"seq"`
	Type    EventType       `json:"type"`
	Source  string          `json:"source"`
	Payload json.RawMessage `json:"payload,omitempty"`
}

type RequestReceivedPayload struct {
	Endpoint string `json:"endpoint"`
	Client   string `json:"client"`
}

type HookStartPayload struct {
	Hook        string `json:"hook"`
	InputDigest string `json:"input_digest"`
}

type RoutedPayload struct {
	Target string `json:"target"`
	Reason string `json:"reason"`
}

type EngineRequestPayload struct {
	Engine string `json:"engine"`
	Hook   string `json:"hook"`
}

type EngineResponsePayload struct {
	Engine     string `json:"engine"`
	Hook       string `json:"hook"`
	OK         bool   `json:"ok"`
	DurationMS int64  `json:"duration_ms"`
}

type ConfidenceScorePayload struct {
	Hook  string  `json:"hook"`
	Score float64 `json:"score"`
}

type HookEndPayload struct {
	Hook       string `json:"hook"`
	Verdict    string `json:"verdict"`
	DurationMS int64  `json:"duration_ms"`
}

type DecisionMadePayload struct {
	Verdict    string  `json:"verdict"`
	Confidence float64 `json:"confidence"`
	StopsAt    string  `json:"stops_at"`
	Route      string  `json:"route,omitempty"`
}

type ErrorPayload struct {
	Stage   string `json:"stage"`
	Message string `json:"message"`
}

type LaggedPayload struct {
	Dropped int `json:"dropped"`
}

func NewEvent(traceID, source string, seq uint64, typ EventType, payload any) Event {
	var raw json.RawMessage
	if payload != nil {
		if b, err := json.Marshal(payload); err == nil {
			raw = b
		}
	}
	return Event{
		V:       SchemaVersion,
		ID:      ulid.Make().String(),
		TS:      time.Now().UTC(),
		TraceID: traceID,
		Seq:     seq,
		Type:    typ,
		Source:  source,
		Payload: raw,
	}
}

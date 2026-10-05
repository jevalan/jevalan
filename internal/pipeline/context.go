package pipeline

type Action int

const (
	Continue Action = iota
	Stop
	Route
)

type Verdict string

const (
	Allow   Verdict = "allow"
	Deny    Verdict = "deny"
	Abstain Verdict = "abstain"
)

type DecisionContext struct {
	TraceID  string
	Endpoint string
	Client   string
	Input    string
	Metadata map[string]string
}

type Result struct {
	Hook    string
	Verdict Verdict
	Score   float64
	Action  Action
	Target  string
	Reason  string
	StopsAt string
}

package topology

import "time"

const DefaultTTL = 600 * time.Millisecond

const MaxClients = 6

type NodeKind int

const (
	KindClient NodeKind = iota
	KindHub
	KindEngine
)

type Node struct {
	ID    string
	Label string
	Kind  NodeKind
}

type Edge struct {
	From string
	To   string
}

type Packet struct {
	TraceID string
	Hook    string
	From    string
	To      string
	Started time.Time
	TTL     time.Duration
	OK      bool
	Failed  bool
}

type Graph struct {
	Nodes        []Node
	Edges        []Edge
	Packets      []Packet
	TraceClients map[string]string
}

func DefaultGraph() Graph {
	return Graph{
		Nodes: []Node{
			{ID: "hub", Label: "jevalon", Kind: KindHub},
			{ID: "jev", Label: "jev", Kind: KindEngine},
			{ID: "laya", Label: "laya", Kind: KindEngine},
		},
		Edges: []Edge{
			{From: "hub", To: "jev"},
			{From: "hub", To: "laya"},
		},
	}
}

func Progress(p Packet, now time.Time) float64 {
	if p.TTL <= 0 {
		return 1
	}
	f := float64(now.Sub(p.Started)) / float64(p.TTL)
	if f < 0 {
		return 0
	}
	if f > 1 {
		return 1
	}
	return f
}

type Placed struct {
	Node Node
	X    int
	Y    int
}

func rel(id string) (float64, float64) {
	switch id {
	case "hub":
		return 0.5, 0.5
	case "jev":
		return 0.88, 0.30
	case "laya":
		return 0.88, 0.70
	}
	return 0.5, 0.5
}

func Layout(g Graph, w, h int) []Placed {
	out := make([]Placed, 0, len(g.Nodes))
	clients := 0
	for _, n := range g.Nodes {
		if n.Kind == KindClient {
			clients++
		}
	}
	clientIndex := 0
	for _, n := range g.Nodes {
		rx, ry := rel(n.ID)
		if n.Kind == KindClient {
			rx = 0.12
			clientIndex++
			if clients > 1 {
				ry = 0.5 + (float64(clientIndex-1)/float64(clients-1)-0.5)*0.72
			} else {
				ry = 0.5
			}
		}
		x, y := int(rx*float64(w)), int(ry*float64(h))
		if w > 0 {
			if x >= w {
				x = w - 1
			}
			if x < 0 {
				x = 0
			}
		}
		if h > 0 {
			if y >= h {
				y = h - 1
			}
			if y < 0 {
				y = 0
			}
		}
		out = append(out, Placed{Node: n, X: x, Y: y})
	}
	return out
}

func Position(placed []Placed, id string) (Placed, bool) {
	for _, p := range placed {
		if p.Node.ID == id {
			return p, true
		}
	}
	return Placed{}, false
}

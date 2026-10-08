package topology

import (
	"encoding/json"
	"strings"
	"time"
	"unicode"

	"github.com/jevalon/jevalon/internal/events"
)

func Reduce(g Graph, e events.Event, now time.Time) Graph {
	g = expire(g, now)
	switch e.Type {
	case events.RequestReceived:
		var p events.RequestReceivedPayload
		if json.Unmarshal(e.Payload, &p) != nil || p.Endpoint != "/v1/decide" {
			return g
		}
		g.TraceClients = cloneTraceClients(g.TraceClients)
		client := strings.TrimSpace(p.Client)
		if client == "" {
			client = "anonymous"
		}
		id := "client:" + client
		if !hasNode(g, id) {
			if clientCount(g) == MaxClients {
				for i, n := range g.Nodes {
					if n.Kind == KindClient {
						g.Nodes = append(g.Nodes[:i], g.Nodes[i+1:]...)
						g.Edges = removeClientEdges(g.Edges, n.ID)
						g.Packets = removeClientPackets(g.Packets, n.ID)
						for trace, clientID := range g.TraceClients {
							if clientID == n.ID {
								delete(g.TraceClients, trace)
							}
						}
						break
					}
				}
			}
			g.Nodes = append(g.Nodes, Node{ID: id, Label: clientLabel(client), Kind: KindClient})
			g.Edges = append(g.Edges, Edge{From: id, To: "hub"})
		}
		g.TraceClients[e.TraceID] = id
		g.Packets = append(g.Packets, queuePacket(g, Packet{TraceID: e.TraceID, From: id, To: "hub", TTL: DefaultTTL, OK: true}, now))
	case events.EngineRequest:
		var p events.EngineRequestPayload
		if json.Unmarshal(e.Payload, &p) != nil || p.Engine == "" {
			return g
		}
		g.Packets = append(g.Packets, queuePacket(g, Packet{TraceID: e.TraceID, Hook: p.Hook, From: "hub", To: p.Engine, TTL: DefaultTTL, OK: true}, now))
	case events.EngineResponse:
		var p events.EngineResponsePayload
		if json.Unmarshal(e.Payload, &p) != nil || p.Engine == "" {
			return g
		}
		if !p.OK {
			for i := range g.Packets {
				if g.Packets[i].TraceID == e.TraceID && g.Packets[i].Hook == p.Hook && g.Packets[i].To == p.Engine {
					g.Packets[i].Failed = true
				}
			}
		}
		g.Packets = append(g.Packets, queuePacket(g, Packet{TraceID: e.TraceID, Hook: p.Hook, From: p.Engine, To: "hub", TTL: DefaultTTL, OK: p.OK, Failed: !p.OK}, now))
		if clientID := g.TraceClients[e.TraceID]; clientID != "" {
			g.Packets = append(g.Packets, queuePacket(g, Packet{TraceID: e.TraceID, From: "hub", To: clientID, TTL: DefaultTTL, OK: p.OK, Failed: !p.OK}, now))
		}
	case events.DecisionMade:
		if g.TraceClients != nil {
			copy := make(map[string]string, len(g.TraceClients))
			for trace, clientID := range g.TraceClients {
				if trace != e.TraceID {
					copy[trace] = clientID
				}
			}
			g.TraceClients = copy
		}
	}
	return g
}

func clientLabel(s string) string {
	var b strings.Builder
	for _, r := range s {
		if unicode.IsPrint(r) && !unicode.IsControl(r) {
			b.WriteRune(r)
		}
		if b.Len() >= 12 {
			break
		}
	}
	if label := strings.TrimSpace(b.String()); label != "" {
		return label
	}
	return "anonymous"
}

func hasNode(g Graph, id string) bool {
	for _, n := range g.Nodes {
		if n.ID == id {
			return true
		}
	}
	return false
}

func cloneTraceClients(m map[string]string) map[string]string {
	copy := make(map[string]string, len(m)+1)
	for trace, clientID := range m {
		copy[trace] = clientID
	}
	return copy
}

func clientCount(g Graph) int {
	count := 0
	for _, n := range g.Nodes {
		if n.Kind == KindClient {
			count++
		}
	}
	return count
}

func removeClientEdges(edges []Edge, id string) []Edge {
	kept := edges[:0]
	for _, edge := range edges {
		if edge.From != id && edge.To != id {
			kept = append(kept, edge)
		}
	}
	return kept
}

func removeClientPackets(packets []Packet, id string) []Packet {
	kept := packets[:0]
	for _, packet := range packets {
		if packet.From != id && packet.To != id {
			kept = append(kept, packet)
		}
	}
	return kept
}

func expire(g Graph, now time.Time) Graph {
	kept := g.Packets[:0]
	for _, p := range g.Packets {
		if now.Sub(p.Started) <= p.TTL {
			kept = append(kept, p)
		}
	}
	g.Packets = kept
	return g
}

func queuePacket(g Graph, packet Packet, now time.Time) Packet {
	channel := packetChannel(packet)
	packet.Started = now
	for _, active := range g.Packets {
		if packetChannel(active) == channel {
			available := active.Started.Add(active.TTL)
			if available.After(packet.Started) {
				packet.Started = available
			}
		}
	}
	return packet
}

func packetChannel(packet Packet) string {
	if strings.HasPrefix(packet.From, "client:") || strings.HasPrefix(packet.To, "client:") {
		return "clients-hub"
	}
	if packet.From == "hub" || packet.To == "hub" {
		return "hub-engines"
	}
	if packet.From < packet.To {
		return packet.From + "\x00" + packet.To
	}
	return packet.To + "\x00" + packet.From
}

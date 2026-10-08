package widget

import (
	"image"
	"time"

	"github.com/NimbleMarkets/ntcharts/canvas"
	"github.com/charmbracelet/lipgloss"
	"github.com/jevalon/jevalon/internal/topology"
	"github.com/jevalon/jevalon/internal/tui/theme"
)

const (
	nodeWidth  = 17
	nodeHeight = 5
)

func DrawTopology(th theme.Theme, g topology.Graph, w, h int) string {
	if w < 68 || h < 15 {
		return th.Footer.Render("Amplía la terminal para ver la topología")
	}
	c := canvas.New(w, h)
	positions := topology.Layout(g, w, h)
	boxes := make(map[string]image.Rectangle, len(g.Nodes))
	clients := make([]image.Rectangle, 0, topology.MaxClients)
	for _, p := range positions {
		if p.Node.Kind == topology.KindClient {
			label := p.Node.Label
			if len([]rune(label)) > 12 {
				label = string([]rune(label)[:12])
			}
			left := max(1, p.X-(len([]rune(label))+2)/2)
			y := min(max(p.Y, 2), h-2)
			r := image.Rect(left, y, left+len([]rune(label))+2, y+1)
			boxes[p.Node.ID] = r
			clients = append(clients, r)
			c.SetStringWithStyle(image.Pt(left, y), "● "+label, th.Title)
			continue
		}
		left := min(max(p.X-nodeWidth/2, 0), w-nodeWidth)
		top := min(max(p.Y-nodeHeight/2, 1), h-nodeHeight-1)
		boxes[p.Node.ID] = image.Rect(left, top, left+nodeWidth, top+nodeHeight)
	}
	hub, jev, laya := boxes["hub"], boxes["jev"], boxes["laya"]
	branchX := (hub.Max.X + jev.Min.X) / 2
	centerY := hub.Min.Y + nodeHeight/2
	if len(clients) == 0 {
		c.SetStringWithStyle(image.Pt(1, centerY), "esperando clientes…", th.Label)
	} else {
		trunkX := hub.Min.X - 6
		firstY, lastY := clients[0].Min.Y, clients[len(clients)-1].Min.Y
		drawVertical(&c, trunkX, firstY, lastY, th.Label)
		for _, r := range clients {
			y := r.Min.Y
			drawHorizontal(&c, r.Max.X, trunkX, y, th.Label)
		}
		drawHorizontal(&c, trunkX, hub.Min.X-2, centerY, th.Label)
		c.SetRuneWithStyle(image.Pt(hub.Min.X-2, centerY), '▶', th.Title)
	}
	drawHorizontal(&c, hub.Max.X, branchX-1, centerY, th.Label)
	jevY, layaY := jev.Min.Y+nodeHeight/2, laya.Min.Y+nodeHeight/2
	drawVertical(&c, branchX, jevY+1, layaY-1, th.Label)
	c.SetRuneWithStyle(image.Pt(branchX, centerY), '┤', th.Label)
	drawBranch(&c, branchX, jevY, jev.Min.X-2, '└', th.Label, th.Title)
	drawBranch(&c, branchX, layaY, laya.Min.X-2, '┌', th.Label, th.Title)
	for _, id := range []string{"hub", "jev", "laya"} {
		box := boxes[id]
		title, subtitle, accent := "JEVALON", "router central", lipgloss.NewStyle().Bold(true).Foreground(lipgloss.Color("81"))
		if id == "jev" {
			title, subtitle, accent = "JEV", "motor", lipgloss.NewStyle().Bold(true).Foreground(lipgloss.Color("177"))
		} else if id == "laya" {
			title, subtitle, accent = "LAYA", "motor", lipgloss.NewStyle().Bold(true).Foreground(lipgloss.Color("177"))
		}
		drawNode(&c, box, title, subtitle, accent, th.Label)
	}
	c.SetStringWithStyle(image.Pt(2, 0), "LIVE ROUTING · CLIENTES → JEVALON → MOTORES", th.Title)
	c.SetRuneWithStyle(image.Pt(2, h-1), '●', th.OK)
	c.SetStringWithStyle(image.Pt(4, h-1), "tráfico en curso", th.Label)
	c.SetRuneWithStyle(image.Pt(25, h-1), '─', th.Label)
	c.SetStringWithStyle(image.Pt(27, h-1), "ruta de conexión", th.Label)
	now := time.Now()
	for _, p := range g.Packets {
		if now.Before(p.Started) {
			continue
		}
		path := packetPath(p.From, p.To, boxes, branchX, centerY, jevY, layaY)
		if len(path) < 2 {
			continue
		}
		pt := pointAlongPath(path, topology.Progress(p, now))
		style := th.Title
		if p.Failed {
			style = th.Err
		}
		c.SetRuneWithStyle(pt, '●', style)
	}
	return c.View()
}

func drawNode(c *canvas.Model, r image.Rectangle, title, subtitle string, accent, line lipgloss.Style) {
	lastX, lastY := r.Max.X-1, r.Max.Y-1
	for x := r.Min.X + 1; x < lastX; x++ {
		c.SetRuneWithStyle(image.Pt(x, r.Min.Y), '─', accent)
		c.SetRuneWithStyle(image.Pt(x, lastY), '─', accent)
	}
	for y := r.Min.Y + 1; y < lastY; y++ {
		c.SetRuneWithStyle(image.Pt(r.Min.X, y), '│', accent)
		c.SetRuneWithStyle(image.Pt(lastX, y), '│', accent)
	}
	for p, ch := range map[image.Point]rune{image.Pt(r.Min.X, r.Min.Y): '╭', image.Pt(lastX, r.Min.Y): '╮', image.Pt(r.Min.X, lastY): '╰', image.Pt(lastX, lastY): '╯'} {
		c.SetRuneWithStyle(p, ch, accent)
	}
	c.SetStringWithStyle(image.Pt(r.Min.X+2, r.Min.Y+2), title, accent)
	c.SetStringWithStyle(image.Pt(r.Min.X+2, r.Min.Y+3), subtitle, line)
}

func drawBranch(c *canvas.Model, x, y, endX int, corner rune, line, arrow lipgloss.Style) {
	c.SetRuneWithStyle(image.Pt(x, y), corner, line)
	drawHorizontal(c, x+1, endX-1, y, line)
	c.SetRuneWithStyle(image.Pt(endX, y), '▶', arrow)
}

func drawHorizontal(c *canvas.Model, fromX, toX, y int, style lipgloss.Style) {
	for x := fromX; x < toX; x++ {
		c.SetRuneWithStyle(image.Pt(x, y), '─', style)
	}
}

func drawVertical(c *canvas.Model, x, fromY, toY int, style lipgloss.Style) {
	for y := fromY; y <= toY; y++ {
		c.SetRuneWithStyle(image.Pt(x, y), '│', style)
	}
}

func packetPath(from, to string, boxes map[string]image.Rectangle, branchX, centerY, jevY, layaY int) []image.Point {
	hub := boxes["hub"]
	if from == "hub" || to == "hub" {
		other := from
		if from == "hub" {
			other = to
		}
		if other != "jev" && other != "laya" {
			client, ok := boxes[other]
			if !ok {
				return nil
			}
			trunkX := hub.Min.X - 6
			path := []image.Point{image.Pt(client.Max.X, client.Min.Y), image.Pt(trunkX, client.Min.Y), image.Pt(trunkX, centerY), image.Pt(hub.Min.X-3, centerY)}
			if from == "hub" {
				return reversePath(path)
			}
			return path
		}
		engineY := jevY
		engine := boxes["jev"]
		if other == "laya" {
			engineY, engine = layaY, boxes["laya"]
		}
		path := []image.Point{image.Pt(hub.Max.X, centerY), image.Pt(branchX, centerY), image.Pt(branchX, engineY), image.Pt(engine.Min.X-3, engineY)}
		if from != "hub" {
			return reversePath(path)
		}
		return path
	}
	return nil
}

func reversePath(path []image.Point) []image.Point {
	for i, j := 0, len(path)-1; i < j; i, j = i+1, j-1 {
		path[i], path[j] = path[j], path[i]
	}
	return path
}

func pointAlongPath(path []image.Point, progress float64) image.Point {
	distance := 0
	for i := 1; i < len(path); i++ {
		distance += abs(path[i].X-path[i-1].X) + abs(path[i].Y-path[i-1].Y)
	}
	if distance == 0 {
		return path[len(path)-1]
	}
	remaining := int(float64(distance) * progress)
	for i := 1; i < len(path); i++ {
		from, to := path[i-1], path[i]
		segment := abs(to.X-from.X) + abs(to.Y-from.Y)
		if remaining <= segment {
			if to.X != from.X {
				step := min(remaining, abs(to.X-from.X))
				return image.Pt(from.X+step*sign(to.X-from.X), from.Y)
			}
			step := min(remaining, abs(to.Y-from.Y))
			return image.Pt(from.X, from.Y+step*sign(to.Y-from.Y))
		}
		remaining -= segment
	}
	return path[len(path)-1]
}

func sign(n int) int {
	if n < 0 {
		return -1
	}
	return 1
}

func abs(n int) int {
	if n < 0 {
		return -n
	}
	return n
}

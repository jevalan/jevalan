package widget

import (
	"github.com/jevalon/jevalon/internal/tui/theme"
)

// Panel frames a body in a bordered box with a title.
func Panel(th theme.Theme, title, body string, width, height int) string {
	if width < 6 {
		width = 6
	}
	style := th.Box.Width(width - 2)
	if height > 0 {
		style = style.Height(height)
	}
	return style.Render(th.Title.Render(title) + "\n" + body)
}

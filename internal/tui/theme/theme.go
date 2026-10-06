package theme

import "github.com/charmbracelet/lipgloss"

type Theme struct {
	Box    lipgloss.Style
	Title  lipgloss.Style
	Label  lipgloss.Style
	Value  lipgloss.Style
	Footer lipgloss.Style
	OK     lipgloss.Style
	Warn   lipgloss.Style
	Err    lipgloss.Style
}

func Default() Theme {
	return Theme{
		Box:    lipgloss.NewStyle().Border(lipgloss.RoundedBorder()).BorderForeground(lipgloss.Color("240")).Padding(0, 1),
		Title:  lipgloss.NewStyle().Bold(true).Foreground(lipgloss.Color("39")),
		Label:  lipgloss.NewStyle().Foreground(lipgloss.Color("245")),
		Value:  lipgloss.NewStyle().Bold(true).Foreground(lipgloss.Color("252")),
		Footer: lipgloss.NewStyle().Foreground(lipgloss.Color("241")),
		OK:     lipgloss.NewStyle().Bold(true).Foreground(lipgloss.Color("84")),
		Warn:   lipgloss.NewStyle().Bold(true).Foreground(lipgloss.Color("214")),
		Err:    lipgloss.NewStyle().Bold(true).Foreground(lipgloss.Color("203")),
	}
}

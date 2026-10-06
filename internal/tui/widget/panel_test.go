package widget

import (
	"strings"
	"testing"

	"github.com/jevalon/jevalon/internal/tui/theme"
)

func TestPanelRendersTitleAndBody(t *testing.T) {
	got := Panel(theme.Default(), "Resumen", "linea uno", 40, 5)
	if !strings.Contains(got, "Resumen") || !strings.Contains(got, "linea uno") {
		t.Fatalf("panel missing content:\n%s", got)
	}
}

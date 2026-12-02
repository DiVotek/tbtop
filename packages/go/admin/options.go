package admin

import (
	"encoding/json"
	"fmt"
	"strconv"
)

// Choice is one entry of a fixed option list. Values ship as strings, as form
// data and URL params are.
type Choice struct {
	Value       any
	Label       string
	Description string
	Disabled    bool
	Display     *ChoiceDisplay
}

// ChoiceDisplay is the rich rendering of a select option.
type ChoiceDisplay struct {
	Image, Subtitle, HTML string
}

// Opt is the short form of a Choice.
func Opt(value any, label string) Choice { return Choice{Value: value, Label: label} }

func (c Choice) wire() map[string]any {
	out := map[string]any{"value": phpString(c.Value), "label": c.Label}
	setIf(out, "description", c.Description)
	if c.Disabled {
		out["disabled"] = true
	}
	if c.Display != nil {
		display := map[string]any{}
		setIf(display, "image", c.Display.Image)
		setIf(display, "subtitle", c.Display.Subtitle)
		setIf(display, "html", c.Display.HTML)
		out["display"] = display
	}

	return out
}

func choicesWire(choices []Choice) []any {
	out := make([]any, 0, len(choices))
	for _, choice := range choices {
		out = append(out, choice.wire())
	}

	return out
}

// EnumCase is one case of an enum-like source: what PHP reads from HasLabel/HasColor/HasDescription.
type EnumCase struct {
	Value       any
	Label       string
	Color       string
	Description string
}

// Enum is an enum-like option source.
type Enum interface {
	Cases() []EnumCase
}

// EnumCases is an Enum from a literal list of cases.
type EnumCases []EnumCase

// Cases implements Enum.
func (e EnumCases) Cases() []EnumCase { return e }

// EnumChoices turns an enum into options: label (or the value), description.
func EnumChoices(enum Enum) []Choice {
	out := []Choice{}
	for _, c := range enum.Cases() {
		out = append(out, Choice{Value: c.Value, Label: caseLabel(c), Description: c.Description})
	}

	return out
}

// EnumBadges turns an enum into badges keyed by the stored value.
func EnumBadges(enum Enum) Badges {
	out := Badges{}
	for _, c := range enum.Cases() {
		out[phpString(c.Value)] = Badge{Label: caseLabel(c), Color: Color(c.Color)}
	}

	return out
}

func caseLabel(c EnumCase) string {
	if c.Label == "" {
		return phpString(c.Value)
	}

	return c.Label
}

// phpString is PHP's (string) cast: true is "1", false is "", nil is "".
func phpString(value any) string {
	switch v := value.(type) {
	case nil:
		return ""
	case string:
		return v
	case bool:
		if v {
			return "1"
		}
		return ""
	case float64:
		return strconv.FormatFloat(v, 'f', -1, 64)
	case float32:
		return strconv.FormatFloat(float64(v), 'f', -1, 32)
	case fmt.Stringer:
		return v.String()
	}

	return fmt.Sprint(value)
}

// ToString is a form or row value as text, the way the wire compares values:
// true is "1", false and nil are "", numbers print without a trailing ".0".
func ToString(value any) string { return phpString(value) }

// RecordOf is a struct (a model) as a form record: its JSON fields by their JSON names.
func RecordOf(v any) (map[string]any, error) {
	raw, err := json.Marshal(v)
	if err != nil {
		return nil, err
	}
	out := map[string]any{}

	return out, json.Unmarshal(raw, &out)
}

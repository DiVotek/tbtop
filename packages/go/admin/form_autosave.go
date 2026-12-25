package admin

// formAutosave is a form's autosave: the page action it runs and its timing,
// as the wire's form `autosave` option.
type formAutosave struct {
	action string
	idle   int
	max    int
}

const (
	defaultAutosaveIdle = 10
	defaultAutosaveMax  = 60
)

// Autosave saves the form in the background by running the page action named
// action (a server action that needs the form, usually WithoutValidation): 10
// seconds after the last change, and at least every 60 seconds while the user
// keeps typing (AutosaveTiming changes both). Off by default; an empty action
// leaves it off for this render, e.g. once the record is published.
//
// The run is quiet: no reload, no toast, the page keeps focus and what is
// typed meanwhile. Of the action's effects only SetFormData on values no field
// renders (a lock version in the record) is applied. A lost connection is
// retried; a refusal (conflict, forbidden, validation, HaltModal) stops
// autosave with one message. Submit and form actions wait for a running
// autosave.
func (f *FormBuilder) Autosave(action string) *FormBuilder {
	f.autosaveTiming().action = action

	return f
}

// AutosaveTiming sets the seconds without a change before an autosave (idle)
// and the most seconds between autosaves while the user keeps typing (max).
// It panics on idle below 1 or max below idle.
func (f *FormBuilder) AutosaveTiming(idle, max int) *FormBuilder {
	if idle < 1 {
		panic("admin: form autosave idle must be at least 1 second")
	}
	if max < idle {
		panic("admin: form autosave max must be at least its idle seconds")
	}
	a := f.autosaveTiming()
	a.idle, a.max = idle, max

	return f
}

func (f *FormBuilder) autosaveTiming() *formAutosave {
	if f.autosave == nil {
		f.autosave = &formAutosave{idle: defaultAutosaveIdle, max: defaultAutosaveMax}
	}

	return f.autosave
}

// wire is the form's `autosave` option, nil while no action is set.
func (a *formAutosave) wire() map[string]any {
	if a == nil || a.action == "" {
		return nil
	}

	return map[string]any{"action": a.action, "idle": a.idle, "max": a.max}
}

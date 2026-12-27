<?php

namespace Tbtop\Admin\Validation;

use Closure;
use Illuminate\Contracts\Validation\ValidationRule;

/**
 * A daterange's end may not come before its start. The picker never builds
 * such a range, so this guards the server against a crafted {from, to}. An
 * open end (either side empty) passes, as Laravel's after_or_equal does.
 */
final class DaterangeOrder implements ValidationRule
{
    public function validate(string $attribute, mixed $value, Closure $fail): void
    {
        if (! is_array($value)) {
            return;
        }
        $from = $value['from'] ?? null;
        $to = $value['to'] ?? null;
        if (! is_string($from) || ! is_string($to) || $from === '' || $to === '') {
            return;
        }
        $start = strtotime($from);
        $end = strtotime($to);
        if ($start !== false && $end !== false && $end < $start) {
            $fail((string) __('validation.after_or_equal', ['date' => $from]));
        }
    }
}

<?php

namespace Tbtop\Admin\Auth;

use Illuminate\Auth\Events\Lockout;
use Illuminate\Auth\SessionGuard;
use Illuminate\Contracts\Auth\Authenticatable;
use Illuminate\Support\Arr;
use Illuminate\Support\Facades\Auth;
use Illuminate\Support\Facades\RateLimiter;
use Illuminate\Support\Facades\Validator;
use Illuminate\Support\Str;
use Illuminate\Validation\ValidationException;
use LogicException;
use Tbtop\Admin\Actions\ActionCtx;
use Tbtop\Admin\Auth\TwoFactor\TwoFactorCodes;
use Tbtop\Admin\Auth\TwoFactor\TwoFactorSession;
use Tbtop\Admin\Dsl\Node;
use Tbtop\Admin\Dsl\S;

/**
 * Email + password sign-in on the panel's guard. Hooks: view(), credentials(),
 * afterAuthenticated(), redirectTo(), throttleKey(), maxAttempts().
 */
abstract class LoginPage extends AuthPage
{
    public static function path(): string
    {
        return 'login';
    }

    public function title(): string
    {
        return __('tbtop-admin::admin.auth.login.title');
    }

    public function view(S $s): Node
    {
        $forgotUrl = ForgotPasswordPage::currentUrl();

        return $s->stack([
            $s->displayText(__('tbtop-admin::admin.auth.login.title'))->variant('heading'),
            $s->form('login', [
                $s->text('email')->label(__('tbtop-admin::admin.auth.login.email'))->required()->rules('email'),
                $s->password('password')->label(__('tbtop-admin::admin.auth.login.password'))->required(),
                $s->checkbox('remember')->label(__('tbtop-admin::admin.auth.login.remember')),
                $s->actionsRow([
                    $s->action('submit')->label(__('tbtop-admin::admin.auth.login.submit'))->color('primary')->submit(),
                    ...($forgotUrl === null ? [] : [
                        $s->action('forgot')->label(__('tbtop-admin::admin.auth.login.forgot'))->url($forgotUrl)->link(),
                    ]),
                ]),
            ])
                ->guardUnsaved(false)
                ->record(['email' => '', 'password' => '', 'remember' => false])
                ->onSubmit(fn (ActionCtx $ctx): string => $this->authenticate($ctx)),
        ]);
    }

    /** @return array<string, mixed> What the guard's provider matches the user by, plus the password. */
    protected function credentials(ActionCtx $ctx): array
    {
        return ['email' => $ctx->form['email'], 'password' => $ctx->form['password']];
    }

    /**
     * Runs after the session is established. A URL sends the user there instead
     * of redirectTo(). For a user the package's two-factor challenge diverts, it
     * runs once the code passes, ahead of the challenge page's redirectTo().
     */
    protected function afterAuthenticated(Authenticatable $user, ActionCtx $ctx): ?string
    {
        return null;
    }

    /**
     * @internal The challenge page's way into the host's afterAuthenticated(); null
     *           when the panel serves no login page.
     */
    public static function afterTwoFactor(Authenticatable $user, ActionCtx $ctx): ?string
    {
        $class = static::hostClass();

        return $class === null ? null : app($class)->afterAuthenticated($user, $ctx);
    }

    /** The URL the guest was bounced from, else the panel root. */
    protected function redirectTo(ActionCtx $ctx): string
    {
        $intended = $ctx->request->session()->pull('url.intended');

        return is_string($intended) && $intended !== '' ? $intended : static::panel()->pathPrefix();
    }

    protected function throttleKey(ActionCtx $ctx): string
    {
        $login = Arr::first(Arr::except($this->credentials($ctx), 'password'));

        return Str::transliterate(Str::lower((string) $login).'|'.$ctx->request->ip());
    }

    /** Failed attempts allowed per throttle key per minute. */
    protected function maxAttempts(): int
    {
        return 5;
    }

    /** The security core — throttle, attempt, regenerate. A subclass that rebuilds view() calls it; override it only to wrap parent::authenticate(). */
    protected function authenticate(ActionCtx $ctx): string
    {
        Validator::make($ctx->form, [
            'email' => ['required', 'string'],
            'password' => ['required', 'string'],
        ])->validate();

        $key = 'tbtop-login|'.$this->throttleKey($ctx);
        $this->assertNotLockedOut($key, $ctx);

        $guard = Auth::guard(static::panel()->guard());
        $remember = (bool) ($ctx->form['remember'] ?? false);
        $challenge = TwoFactorChallengePage::currentUrl();
        // With a challenge page, once() checks the password without signing in (it fires Attempting and Failed
        // as attempt() does): a user with a second factor is signed in once the code passes.
        if (! ($challenge === null ? $guard->attempt($this->credentials($ctx), $remember) : $guard->once($this->credentials($ctx)))) {
            RateLimiter::increment($key);
            throw ValidationException::withMessages(['email' => __('auth.failed')]);
        }

        RateLimiter::clear($key);
        $user = $guard->user() ?? throw new LogicException('The guard accepted the credentials but holds no user.');
        $ctx->request->session()->regenerate();
        $twoFactor = new TwoFactorSession($ctx->request->session(), static::panel()->guard());
        // A sign-in parked earlier in this browser must not outlive this one: the challenge would complete it.
        $twoFactor->forgetParked();
        if ($challenge !== null && TwoFactorCodes::isEnabled($user)) {
            $twoFactor->park($user, $remember);
            if ($guard instanceof SessionGuard) {
                $guard->forgetUser();
            }

            return $challenge;
        }
        if ($challenge !== null) {
            $guard->login($user, $remember);
        }

        return $this->afterAuthenticated($user, $ctx) ?? $this->redirectTo($ctx);
    }

    /** Fires Lockout and refuses the attempt once $key has used up maxAttempts(). */
    private function assertNotLockedOut(string $key, ActionCtx $ctx): void
    {
        if (! RateLimiter::tooManyAttempts($key, $this->maxAttempts())) {
            return;
        }
        event(new Lockout($ctx->request));
        $seconds = RateLimiter::availableIn($key);
        throw ValidationException::withMessages([
            'email' => __('auth.throttle', ['seconds' => $seconds, 'minutes' => ceil($seconds / 60)]),
        ]);
    }
}

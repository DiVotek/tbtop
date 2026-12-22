<?php

namespace Tbtop\Admin\Http;

use Illuminate\Http\RedirectResponse;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Validator;
use Inertia\Inertia;
use Symfony\Component\HttpKernel\Exception\NotFoundHttpException;
use Tbtop\Admin\Actions\ActionCtx;
use Tbtop\Admin\Actions\Effects;
use Tbtop\Admin\Dsl\DatetimeInput;
use Tbtop\Admin\Dsl\RuleWalker;
use Tbtop\Admin\Validation\EmbedsRule;
use Tbtop\Admin\Validation\InactiveLocales;

final class FormSubmitController
{
    use AuthorizesPage;

    public function __invoke(Request $request): RedirectResponse
    {
        $this->authorizePageGate($request);

        $tbtopForm = (string) $request->route('tbtopForm');
        $resolved = ResolvedPage::fromRequest($request);
        $form = $resolved->s->reachableForm($tbtopForm);
        $handler = $form?->submitHandler();
        if ($form === null || $handler === null) {
            throw new NotFoundHttpException("Form \"{$tbtopForm}\" is not submittable on this page.");
        }

        $rules = RuleWalker::bindUploadPaths($form->collectRules(), $form->getFields(), $form->recordData());
        $input = DatetimeInput::normalize($form->applySecretInput(RichtextInput::restore($request, $request->all())), $form->getFields());
        $validator = Validator::make($input, $rules, [], $form->collectAttributes());
        $validated = EmbedsRule::applyDeclaredKeys($validator->getRules(), $validator->validate());
        $validated = InactiveLocales::keep($validator->getRules(), $input, $validated);
        $ctx = new ActionCtx(
            request: $request,
            user: $request->user(),
            form: $validated,
            params: ResolvedPage::routeParams($request),
        );
        $result = $handler($ctx);

        if (is_string($result)) {
            return redirect($result);
        }

        // Native Inertia flash: re-delivered per response (shared props are
        // deduped by preserveEqualProps on identical consecutive submits)
        // and excluded from history state (no toast replay on back-nav).
        Inertia::flash('tbtop.effects', $result instanceof Effects ? $result->jsonSerialize() : []);

        return back();
    }
}

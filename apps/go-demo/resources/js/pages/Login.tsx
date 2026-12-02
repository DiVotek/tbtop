import { Form } from '@inertiajs/react';

export default function Login() {
    return (
        <div className="flex min-h-screen items-center justify-center bg-gray-50 px-6">
            <Form
                action="/admin/login"
                method="post"
                className="w-full max-w-sm space-y-4 rounded-lg border border-gray-200 bg-white p-6"
            >
                {({ errors, processing }) => (
                    <>
                        <h1 className="text-lg font-semibold text-gray-900">Sign in</h1>
                        <label className="block space-y-1 text-sm text-gray-700">
                            <span>Email</span>
                            <input
                                name="email"
                                type="email"
                                autoComplete="username"
                                className="w-full rounded-md border border-gray-300 px-3 py-1.5"
                            />
                            {errors.email && <span className="text-red-600">{errors.email}</span>}
                        </label>
                        <label className="block space-y-1 text-sm text-gray-700">
                            <span>Password</span>
                            <input
                                name="password"
                                type="password"
                                autoComplete="current-password"
                                className="w-full rounded-md border border-gray-300 px-3 py-1.5"
                            />
                            {errors.password && <span className="text-red-600">{errors.password}</span>}
                        </label>
                        <label className="flex items-center gap-2 text-sm text-gray-700">
                            <input name="remember" type="checkbox" value="1" />
                            <span>Remember me</span>
                        </label>
                        <button
                            type="submit"
                            disabled={processing}
                            className="w-full rounded-md bg-gray-900 px-3 py-1.5 text-sm text-white"
                        >
                            Sign in
                        </button>
                    </>
                )}
            </Form>
        </div>
    );
}

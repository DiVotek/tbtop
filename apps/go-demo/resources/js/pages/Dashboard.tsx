import { Form } from '@inertiajs/react';

interface Props {
    user: { name: string; email: string };
    posts: number;
}

export default function Dashboard({ user, posts }: Props) {
    return (
        <div className="mx-auto max-w-2xl space-y-4 p-6 text-gray-700">
            <h1 className="text-lg font-semibold text-gray-900">tbtop · go</h1>
            <p>
                Signed in as {user.name} ({user.email}). The database holds {posts} posts.
            </p>
            <p className="text-sm text-gray-400">The admin panel replaces this page once the Go package lands.</p>
            <Form action="/admin/logout" method="post">
                <button type="submit" className="rounded-md border border-gray-300 px-3 py-1.5 text-sm">
                    Sign out
                </button>
            </Form>
        </div>
    );
}

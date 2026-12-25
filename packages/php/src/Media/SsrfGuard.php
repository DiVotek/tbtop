<?php

namespace Tbtop\Admin\Media;

/**
 * Default-deny SSRF guard. Public IPv4/IPv6 resolved via DNS is the only
 * accept path — anything ambiguous (unresolvable host, private range,
 * non-standard IP encoding, .local/.localhost TLD) is blocked.
 */
final class SsrfGuard
{
    private const ALLOWED_SCHEMES = ['http', 'https'];

    /**
     * Returns true when the URL must be blocked.
     */
    public static function isBlocked(string $url): bool
    {
        return self::pinnedDnsCurlOption($url) === [];
    }

    /**
     * Returns a Guzzle curl option array that pins DNS for the given URL to the
     * IP we validated, closing the TOCTOU gap between validation and the
     * actual request. Returns [] when the URL is unsafe or cannot be pinned.
     *
     * @return array<string, array<int, mixed>>
     */
    public static function pinnedDnsCurlOption(string $url): array
    {
        $parts = parse_url($url);
        if (! is_array($parts)) {
            return [];
        }

        $scheme = isset($parts['scheme']) ? strtolower((string) $parts['scheme']) : '';
        $originalHost = (string) ($parts['host'] ?? '');
        $host = self::normalizeHost($originalHost);
        if (! in_array($scheme, self::ALLOWED_SCHEMES, true)
            || $host === null
            || (! self::isLiteralIp($host) && self::isSuspiciousHostname($host))) {
            return [];
        }

        $ip = self::pinnableIp($host);
        if ($ip === null) {
            return [];
        }

        $port = $parts['port'] ?? null;
        $port = is_int($port) ? $port : ($scheme === 'https' ? 443 : 80);

        return [
            'curl' => [
                CURLOPT_RESOLVE => ["{$originalHost}:{$port}:{$ip}"],
            ],
        ];
    }

    /** The IP to pin: the host itself or its first resolved address, null unless every candidate is public. */
    private static function pinnableIp(string $host): ?string
    {
        if (self::isLiteralIp($host)) {
            return self::isPublicIp($host) ? $host : null;
        }

        $ips = self::resolveAll($host);
        foreach ($ips as $resolvedIp) {
            if (! self::isPublicIp($resolvedIp)) {
                return null;
            }
        }

        return $ips[0] ?? null;
    }

    private static function normalizeHost(string $host): ?string
    {
        $host = trim($host, '[]');
        $host = strtolower($host);

        if ($host === '' || $host === 'localhost') {
            return null;
        }

        if (str_ends_with($host, '.local') || str_ends_with($host, '.localhost')) {
            return null;
        }

        return $host;
    }

    private static function isLiteralIp(string $host): bool
    {
        return filter_var($host, FILTER_VALIDATE_IP) !== false;
    }

    private static function isPublicIp(string $ip): bool
    {
        return filter_var(
            $ip,
            FILTER_VALIDATE_IP,
            FILTER_FLAG_NO_PRIV_RANGE | FILTER_FLAG_NO_RES_RANGE,
        ) !== false;
    }

    /**
     * Reject hostnames that look like non-standard IP encodings (hex, octal,
     * decimal integer). A legitimate hostname contains at least one letter
     * outside hex digits; a legitimate dotted IPv4 passes isLiteralIp().
     */
    private static function isSuspiciousHostname(string $host): bool
    {
        if (preg_match('/^0x[0-9a-f]+$/i', $host) === 1) {
            return true;
        }

        if (preg_match('/^[0-9]+$/', $host) === 1) {
            return true;
        }

        if (str_contains($host, '.') && preg_match('/^[0-9a-fx.]+$/i', $host) === 1) {
            return ! self::isLiteralIp($host);
        }

        return false;
    }

    /** @return list<string> */
    private static function resolveAll(string $host): array
    {
        $records = @dns_get_record($host, DNS_A + DNS_AAAA);

        if ($records === false || $records === []) {
            return [];
        }

        $ips = [];
        foreach ($records as $record) {
            if (isset($record['ip']) && is_string($record['ip'])) {
                $ips[] = $record['ip'];
            } elseif (isset($record['ipv6']) && is_string($record['ipv6'])) {
                $ips[] = $record['ipv6'];
            }
        }

        return $ips;
    }
}
